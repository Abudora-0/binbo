//! The tray icon, its state badge, and the popup that opens from it.

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use tauri::{
    async_runtime,
    image::Image,
    tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::{
    desktop,
    sync::{Outcome, PairView, Schedule},
};

pub const LABEL: &str = "tray";
const ICON_ID: &str = "binbo";
const WIDTH: f64 = 380.0;
const FIRST_HEIGHT: f64 = 480.0;
const GAP: f64 = 8.0;
/// Clicking the icon first takes focus from the open popup, which hides it. A
/// click this soon after is that same click, not a request to reopen.
const SAME_CLICK: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    InStep,
    Syncing,
    Review,
    Problem,
    Paused,
}

impl Badge {
    /// What the icon should show. The first that applies wins.
    pub fn of(paused: bool, engine_failed: bool, pairs: &[PairView]) -> Self {
        let any = |test: fn(&PairView) -> bool| pairs.iter().any(test);
        if paused {
            Self::Paused
        } else if any(|view| view.progress.is_some()) {
            Self::Syncing
        } else if engine_failed
            || any(|view| {
                matches!(
                    view.pair.last_status,
                    Some(Outcome::Failed | Outcome::Interrupted)
                )
            })
        {
            Self::Problem
        } else if any(|view| {
            view.pair.last_status == Some(Outcome::Review)
                // A scheduled pair does nothing until its first review.
                || (view.pair.settings.schedule != Schedule::Manual
                    && view.pair.reviewed_at.is_none())
        }) {
            Self::Review
        } else {
            Self::InStep
        }
    }

    fn picture(self) -> &'static [u8] {
        match self {
            Self::InStep => include_bytes!("../icons/tray/in-step.png"),
            Self::Syncing => include_bytes!("../icons/tray/syncing.png"),
            Self::Review => include_bytes!("../icons/tray/review.png"),
            Self::Problem => include_bytes!("../icons/tray/problem.png"),
            Self::Paused => include_bytes!("../icons/tray/paused.png"),
        }
    }

    fn tooltip(self, pairs: &[PairView]) -> &'static str {
        match self {
            // The icon is also calm when there is simply nothing to report.
            Self::InStep if pairs.is_empty() => "Binbo: nothing to sync yet",
            Self::InStep
                if pairs
                    .iter()
                    .any(|view| view.pair.last_status != Some(Outcome::Ok)) =>
            {
                "Binbo: not everything is synced"
            }
            Self::InStep => "Binbo: in step",
            Self::Syncing => "Binbo: syncing",
            Self::Review => "Binbo: needs your review",
            Self::Problem => "Binbo: something went wrong",
            Self::Paused => "Binbo: paused",
        }
    }
}

struct Placement {
    /// Where the icon was last clicked.
    anchor: PhysicalPosition<f64>,
    height: f64,
    hidden_at: Option<Instant>,
    /// The popup is new and waits to learn its height before showing.
    awaiting_height: bool,
}

pub struct Popup(Mutex<Placement>);

impl Default for Popup {
    fn default() -> Self {
        Self(Mutex::new(Placement {
            anchor: PhysicalPosition::default(),
            height: FIRST_HEIGHT,
            hidden_at: None,
            awaiting_height: false,
        }))
    }
}

impl Popup {
    fn placement(&self) -> MutexGuard<'_, Placement> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Popup::default());
    TrayIconBuilder::with_id(ICON_ID)
        .icon(Image::from_bytes(Badge::InStep.picture())?)
        .tooltip("Binbo")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            {
                toggle(tray.app_handle(), position);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn show_badge(app: &AppHandle, badge: Badge, pairs: &[PairView]) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(ICON_ID) {
        tray.set_icon(Some(Image::from_bytes(badge.picture())?))?;
        tray.set_tooltip(Some(badge.tooltip(pairs)))?;
    }
    Ok(())
}

pub fn set_visible(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    if !visible {
        hide(app);
    }
    match app.tray_by_id(ICON_ID) {
        Some(tray) => tray.set_visible(visible),
        None => Ok(()),
    }
}

pub fn hide(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        app.state::<Popup>().placement().hidden_at = Some(Instant::now());
        report(desktop::conceal(&window));
    }
}

/// Sizes the popup to its contents. `height` is in CSS pixels.
pub fn fit(app: &AppHandle, height: f64) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let show = {
        let popup = app.state::<Popup>();
        let mut placement = popup.placement();
        placement.height = height;
        std::mem::take(&mut placement.awaiting_height)
    };
    if show {
        open(app, &window);
    } else {
        report(place(app, &window));
    }
}

fn toggle(app: &AppHandle, anchor: PhysicalPosition<f64>) {
    let popup = app.state::<Popup>();
    popup.placement().anchor = anchor;
    match app.get_webview_window(LABEL) {
        Some(window) if window.is_visible().unwrap_or(false) => hide(app),
        Some(window) => {
            let hidden_at = popup.placement().hidden_at;
            if hidden_at.is_none_or(|when| when.elapsed() > SAME_CLICK) {
                open(app, &window);
            }
        }
        None => {
            popup.placement().awaiting_height = true;
            let app = app.clone();
            // Building a window inside an event handler deadlocks on Windows.
            async_runtime::spawn(async move {
                let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::default())
                    .title("Binbo")
                    .inner_size(WIDTH, FIRST_HEIGHT)
                    .decorations(false)
                    .resizable(false)
                    .maximizable(false)
                    .minimizable(false)
                    .skip_taskbar(true)
                    .always_on_top(true)
                    .visible(false)
                    .build();
                report(built.map(drop));
            });
        }
    }
}

fn open(app: &AppHandle, window: &WebviewWindow) {
    report(
        place(app, window)
            .and_then(|()| desktop::reveal(window))
            .and_then(|()| window.set_focus()),
    );
}

fn place(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let (anchor, height) = {
        let popup = app.state::<Popup>();
        let placement = popup.placement();
        (placement.anchor, placement.height)
    };
    let monitor = match window.monitor_from_point(anchor.x, anchor.y)? {
        Some(monitor) => Some(monitor),
        None => window.primary_monitor()?,
    };
    let Some(monitor) = monitor else {
        return Ok(());
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let height = height.min(f64::from(area.size.height) / scale - 2.0 * GAP);
    window.set_size(LogicalSize::new(WIDTH, height))?;
    window.set_position(beside(
        anchor,
        (WIDTH * scale, height * scale),
        (area.position.x.into(), area.position.y.into()),
        (area.size.width.into(), area.size.height.into()),
        GAP * scale,
    ))
}

/// Centred on the icon and against whichever edge of the work area it is nearest,
/// so it works with the taskbar at the bottom or the top.
fn beside(
    anchor: PhysicalPosition<f64>,
    (width, height): (f64, f64),
    (left, top): (f64, f64),
    (area_width, area_height): (f64, f64),
    gap: f64,
) -> PhysicalPosition<i32> {
    let x = (anchor.x - width / 2.0)
        .min(left + area_width - width - gap)
        .max(left + gap);
    let y = if anchor.y > top + area_height / 2.0 {
        top + area_height - height - gap
    } else {
        top + gap
    };
    PhysicalPosition::new(x.round() as i32, y.round() as i32)
}

fn report(result: tauri::Result<()>) {
    if let Err(error) = result {
        log::warn!("tray popup: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::{Mode, Pair, Settings};

    fn view(schedule: Schedule, reviewed: bool, status: Option<Outcome>) -> PairView {
        PairView {
            pair: Pair {
                id: 1,
                settings: Settings {
                    account_id: 1,
                    local_path: r"D:\a".into(),
                    remote_path: "a".into(),
                    mode: Mode::OneWayUp,
                    skip_gdocs: true,
                    schedule,
                },
                enabled: true,
                reviewed_at: reviewed.then(|| "2026-01-01T00:00:00Z".into()),
                last_run_at: None,
                last_status: status,
            },
            progress: None,
        }
    }

    #[test]
    fn the_badge_shows_the_most_pressing_state() {
        let fine = view(Schedule::Manual, true, Some(Outcome::Ok));
        let failed = view(Schedule::Manual, true, Some(Outcome::Failed));
        let waiting = view(Schedule::Hourly, false, None);
        let draft = view(Schedule::Manual, false, None);

        assert_eq!(Badge::of(false, false, &[]), Badge::InStep);
        assert_eq!(Badge::of(false, false, &[fine, draft]), Badge::InStep);
        assert_eq!(Badge::of(false, false, &[waiting]), Badge::Review);
        let both = [view(Schedule::Hourly, false, None), failed];
        assert_eq!(Badge::of(false, false, &both), Badge::Problem);
        assert_eq!(Badge::of(false, true, &[]), Badge::Problem);
        assert_eq!(Badge::of(true, true, &both), Badge::Paused);
    }

    #[test]
    fn the_tooltip_says_in_step_only_when_every_pair_is() {
        let fine = || view(Schedule::Manual, true, Some(Outcome::Ok));
        let tooltip = |pairs: &[PairView]| Badge::InStep.tooltip(pairs);

        assert_eq!(tooltip(&[]), "Binbo: nothing to sync yet");
        assert_eq!(tooltip(&[fine()]), "Binbo: in step");
        let unrun = [fine(), view(Schedule::Manual, false, None)];
        assert_eq!(tooltip(&unrun), "Binbo: not everything is synced");
        let cancelled = [view(Schedule::Manual, true, Some(Outcome::Cancelled))];
        assert_eq!(tooltip(&cancelled), "Binbo: not everything is synced");
    }

    #[test]
    fn the_popup_stays_on_screen() {
        let area = ((0.0, 0.0), (1920.0, 1032.0));
        let at = |x, y| beside((x, y).into(), (380.0, 500.0), area.0, area.1, 8.0);
        // Taskbar below, icon near the right edge.
        assert_eq!(at(1900.0, 1060.0), PhysicalPosition::new(1532, 524));
        // Taskbar above.
        assert_eq!(at(960.0, 20.0), PhysicalPosition::new(770, 8));
        assert_eq!(at(0.0, 1060.0).x, 8);
    }
}
