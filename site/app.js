const $ = (selector) => document.querySelector(selector);
const $$ = (selector) => [...document.querySelectorAll(selector)];

/* Icons, drawn the same way as src/components/FileIcon.tsx */

const SHEET = "M5 2h14l8 8v22a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z";
const FOLD = "M19 2v6a2 2 0 0 0 2 2h6z";

function glyph(kind, ink) {
  const line = `fill="none" style="stroke:${ink}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"`;
  const solid = `style="fill:${ink}"`;
  const shapes = {
    document: `<path d="M8 13h8M8 17.5h14M8 22h14" ${line}/>`,
    spreadsheet: `<path d="M8 12.5h14v10H8zM8 17.5h14M14 12.5v10" ${line}/>`,
    slides: `<path d="M8 12.5h14v8H8zM15 20.5v2.5M12 23h6" ${line}/>`,
    pdf: `<path d="M11 11.5h8v12l-4-3-4 3z" ${solid}/>`,
    image: `<g ${solid}><circle cx="11.5" cy="13.5" r="2"/><path d="M7 23l6-7 3.5 4 2.5-3 4 6z"/></g>`,
    video: `<path d="M11 11.5l11 6-11 6z" ${solid}/>`,
    audio: `<path d="M13 20.5v-8l8-1.5v8" ${line}/><circle cx="11" cy="20.8" r="2.3" ${solid}/><circle cx="19" cy="19.3" r="2.3" ${solid}/>`,
    archive: `<path d="M15 4v11" fill="none" style="stroke:${ink}" stroke-width="2.6" stroke-dasharray="2.2 2.2"/><rect x="12" y="15.5" width="6" height="7.5" rx="1.6" ${solid}/>`,
  };
  return shapes[kind] ?? "";
}

function fileIcon(kind, extension = "", size = 30, hollow = false) {
  const height = (size * 36) / 30;
  const open = `<svg width="${size}" height="${height}" viewBox="0 0 30 36" aria-hidden="true">`;
  if (kind === "folder") {
    return `${open}<path d="M2 9a2 2 0 0 1 2-2h8l3 3h11a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" style="fill:var(--drive-icon)"/><path d="M2 15h26v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#fff" fill-opacity=".28"/></svg>`;
  }
  const color = `var(--file-${kind})`;
  const ink = hollow ? color : `var(--file-${kind}-glyph)`;
  const label = hollow ? "" : extension.toUpperCase();
  const sheet = hollow ? `fill:var(--panel);stroke:${color}` : `fill:${color}`;
  const text = label
    ? `<text x="15" y="30.5" text-anchor="middle" style="fill:${ink};font:700 ${label.length > 3 ? 7.4 : 8.4}px var(--sans)">${label}</text>`
    : "";
  return `${open}<path d="${SHEET}" style="${sheet}" stroke-width="${hollow ? 1.8 : 0}"/><path d="${FOLD}" style="fill:${hollow ? color : "#fff"}" fill-opacity="${hollow ? 0.35 : 0.45}"/><g${label ? "" : ' transform="translate(0 4)"'}>${glyph(kind, ink)}</g>${text}</svg>`;
}

const KINDS = {
  folder: "Folder",
  document: "Document",
  spreadsheet: "Spreadsheet",
  slides: "Presentation",
  pdf: "PDF",
  image: "Image",
  video: "Video",
  audio: "Audio",
  archive: "Archive",
};

function pressOnly(buttons, chosen, attribute = "aria-pressed") {
  for (const button of buttons) button.setAttribute(attribute, String(button === chosen));
}

/* The file browser in the hero */

const DRIVES = [
  {
    name: "Personal",
    mail: "you@gmail.com",
    free: "8.4 GB",
    used: 44,
    folder: "Photos",
    files: [
      ["Trips", "folder", "", "18 items", "2 Dec"],
      ["Lake at dusk.jpg", "image", "jpg", "4.2 MB", "28 Nov"],
      ["Birthday clip.mp4", "video", "mp4", "212 MB", "21 Nov"],
      ["Tax return.pdf", "pdf", "pdf", "880 KB", "9 Nov"],
      ["Voice note.mp3", "audio", "mp3", "3.1 MB", "2 Nov"],
    ],
    synced: "Not in a synced pair",
  },
  {
    name: "University",
    mail: "you@university.edu",
    free: "61.2 GB",
    used: 39,
    folder: "Thesis",
    files: [
      ["Figures", "folder", "", "34 items", "4 Dec"],
      ["Chapter 3 draft.docx", "document", "docx", "1.8 MB", "5 Dec"],
      ["Survey results.xlsx", "spreadsheet", "xlsx", "640 KB", "3 Dec"],
      ["Defence slides.pptx", "slides", "pptx", "9.4 MB", "1 Dec"],
      ["Reading list.pdf", "pdf", "pdf", "2.2 MB", "26 Nov"],
    ],
    synced: "Synced with D:\\Documents\\Thesis",
  },
  {
    name: "Work",
    mail: "you@company.com",
    free: "3.1 GB",
    used: 79,
    folder: "Handover",
    files: [
      ["Contracts", "folder", "", "7 items", "30 Nov"],
      ["Quarterly numbers.xlsx", "spreadsheet", "xlsx", "1.1 MB", "4 Dec"],
      ["Brand assets.zip", "archive", "zip", "486 MB", "19 Nov"],
      ["Kickoff.pptx", "slides", "pptx", "14 MB", "12 Nov"],
      ["Office tour.mp4", "video", "mp4", "1.2 GB", "3 Nov"],
    ],
    synced: "Not in a synced pair",
  },
];
// Blue, green and yellow, in the order the app hands them out.
const DRIVE_BAR = [20, 26, 22];

const workspace = $("#workspace");
let drive = 0;

$("#total-free").textContent = "72.7 GB free";
$("#total-bar").innerHTML = DRIVE_BAR.map((width, index) => `<i class="d${index}" style="width:${width}%"></i>`).join("");

$("#tabs").innerHTML = DRIVES.map(
  (item, index) => `<button type="button" class="tab d${index}" style="z-index:${3 - index}">
    <span class="tab-name">${item.name}</span>
    <span class="tab-mail">${item.mail}</span>
    <span class="tab-free">${item.free} free</span>
    <span class="tab-bar"><span style="width:${item.used}%"></span></span>
  </button>`,
).join("");

function showDrive(index) {
  drive = index;
  const item = DRIVES[index];
  const tabs = $$(".tab");
  pressOnly(tabs, tabs[index]);
  tabs.forEach((tab, at) => (tab.style.zIndex = at === index ? 4 : 3 - at));
  workspace.className = `workspace d${index}`;
  $("#crumbs").textContent = `${item.name} / ${item.folder}`;
  $("#folder-title").textContent = item.folder;
  $("#files").innerHTML = item.files
    .map(
      ([name, kind, extension, size, when], at) => `<li><button type="button" class="file" style="--n:${at}" data-at="${at}">
        ${fileIcon(kind, extension, 28)}<span class="name">${name}</span><span class="size">${size}</span><span class="when">${when}</span>
      </button></li>`,
    )
    .join("");
  select(1);
}

function select(at) {
  const item = DRIVES[drive];
  const [name, kind, extension, size, when] = item.files[at];
  const rows = $$(".file");
  pressOnly(rows, rows[at]);
  $("#selected").innerHTML = `${fileIcon(kind, extension, 46)}
    <h3>${name}</h3><span class="pill">${KINDS[kind]}</span>
    <dl>
      <div><dt>Size</dt><dd>${size}</dd></div>
      <div><dt>Changed</dt><dd>${when}</dd></div>
      <div><dt>Account</dt><dd>${item.mail}</dd></div>
    </dl>
    <p class="selected-sync">${item.synced}</p>`;
}

$("#tabs").addEventListener("click", (event) => {
  const tab = event.target.closest(".tab");
  if (tab) showDrive($$(".tab").indexOf(tab));
});
$("#files").addEventListener("click", (event) => {
  const row = event.target.closest(".file");
  if (row) select(Number(row.dataset.at));
});
showDrive(0);

// Replay the drop when the bin is clicked.
$(".bin").addEventListener("click", () => {
  for (const part of $$(".bin .doc, .bin .box")) {
    part.style.animation = "none";
    void part.getBoundingClientRect();
    part.style.animation = "";
  }
});

/* Preview */

const bars = Array.from({ length: 36 }, (_, n) => {
  const height = 0.25 + Math.abs(Math.sin(n * 1.7)) * 0.75;
  return `<i style="--h:${height.toFixed(2)};--n:${n}"></i>`;
}).join("");

const PREVIEWS = [
  {
    kind: "image",
    extension: "jpg",
    name: "Lake at dusk.jpg",
    detail: "4.2 MB",
    body: `<svg class="art" viewBox="0 0 400 230" preserveAspectRatio="xMidYMid slice" role="img" aria-label="A drawing of a lake below mountains at dusk">
      <rect width="400" height="230" rx="8" fill="#2b3d6b"/><circle cx="292" cy="76" r="30" fill="#f5c531"/>
      <path d="M0 150L86 62l62 66 52-44 92 82 40-30 68 54v40H0z" fill="#4a73d8"/>
      <path d="M0 168l70-34 80 44 96-30 154 30v52H0z" fill="#1f7a45"/>
      <rect y="186" width="400" height="44" fill="#14213d"/><path d="M262 196h62M276 207h34M70 214h52" stroke="#f5c531" stroke-width="3" stroke-linecap="round"/></svg>`,
  },
  {
    kind: "pdf",
    extension: "pdf",
    name: "Reading list.pdf",
    detail: "Page 1 of 6",
    body: `<div class="page-sheet"><strong>Reading list</strong>${"<i></i>".repeat(14)}</div>`,
  },
  {
    kind: "video",
    extension: "mp4",
    name: "Birthday clip.mp4",
    detail: "Streaming",
    body: `<svg width="86" height="86" viewBox="0 0 86 86" aria-hidden="true"><circle cx="43" cy="43" r="43" fill="#55c3da"/><path d="M33 25l29 18-29 18z" fill="#05232b"/></svg><span class="scrub"><i></i></span>`,
  },
  {
    kind: "audio",
    extension: "mp3",
    name: "Voice note.mp3",
    detail: "Streaming",
    body: `<div class="wave" aria-hidden="true">${bars}</div>`,
  },
  {
    kind: "document",
    extension: "txt",
    name: "packing.txt",
    detail: "Text",
    body: `<pre>charger\nstudent card\nthesis printout, two copies\nthe good headphones\n\ncall home on Sunday</pre>`,
  },
  {
    kind: "document",
    extension: "gdoc",
    name: "Meeting notes",
    detail: "Google Docs",
    hollow: true,
    body: `<div><p>This one lives in Google Drive.</p><span class="btn">Open in browser</span></div>`,
  },
  {
    kind: "archive",
    extension: "zip",
    name: "Brand assets.zip",
    detail: "486 MB",
    body: `<div><p>No preview for archives.</p><span class="btn">Download</span></div>`,
  },
];

$("#kinds").innerHTML = PREVIEWS.map(
  (item) => `<button type="button" class="kind" aria-label="${item.name}">${fileIcon(item.kind, item.extension, 38, item.hollow)}<span>${item.extension.toUpperCase()}</span></button>`,
).join("");

let preview = 0;
function showPreview(index) {
  preview = (index + PREVIEWS.length) % PREVIEWS.length;
  const item = PREVIEWS[preview];
  const kinds = $$(".kind");
  pressOnly(kinds, kinds[preview]);
  $("#stage").innerHTML = `<div class="stage-bar"><span>${item.name}</span><span>${item.detail}</span></div><div class="stage-view">${item.body}</div>`;
}

$("#kinds").addEventListener("click", (event) => {
  const button = event.target.closest(".kind");
  if (button) showPreview($$(".kind").indexOf(button));
});
$("#kinds").addEventListener("keydown", (event) => {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
  if (!step) return;
  event.preventDefault();
  showPreview(preview + step);
  $$(".kind")[preview].focus();
});
showPreview(0);

/* Dry run and the safety check */

const SCENARIOS = {
  normal: {
    tiles: [12, 3, 2],
    changes: [
      ["Chapter 3 draft.docx", "document", "docx", "Newer on this PC", "update"],
      ["interview-07.mp3", "audio", "mp3", "New on this PC", "add"],
      ["old outline.docx", "document", "docx", "Missing on this PC", "trash"],
    ],
    action: "Sync 17 changes",
    done: "Synced. The 2 removed files are in the Drive trash.",
  },
  emptied: {
    tiles: [0, 0, 41],
    changes: [],
    action: "Sync 41 changes",
    done: "Synced because you typed it. The files are in the Drive trash.",
  },
};
const WANTED = "DELETE 41";

const confirmForm = $("#confirm");
const go = $("#go");
let scenario = "normal";
let run = null;

function count(element, to) {
  const from = Number(element.textContent);
  const started = performance.now();
  const frame = (now) => {
    const done = Math.min(1, (now - started) / 500);
    element.textContent = Math.round(from + (to - from) * done);
    if (done < 1) requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}

function allowSync() {
  go.disabled = scenario === "normal" ? !$("#ack-box").checked : $("#phrase-box").value.trim().toUpperCase() !== WANTED;
}

function showScenario(name) {
  clearTimeout(run);
  scenario = name;
  const data = SCENARIOS[name];
  const emptied = name === "emptied";
  ["#tile-add", "#tile-update", "#tile-trash"].forEach((id, index) => count($(id), data.tiles[index]));
  $(".tile.trash").classList.toggle("alarmed", emptied);
  $("#alarm").hidden = !emptied;
  $("#changes").hidden = emptied;
  $("#changes").innerHTML = data.changes
    .map(
      ([file, kind, extension, detail, action], n) => `<li class="change" style="--n:${n}">${fileIcon(kind, extension, 22)}
        <span><b>${file}</b><small>${detail}</small></span>
        <span class="action ${action}">${action[0].toUpperCase() + action.slice(1)}</span></li>`,
    )
    .join("");
  $("#ack").hidden = emptied;
  $("#phrase").hidden = !emptied;
  $("#ack-box").checked = false;
  $("#phrase-box").value = "";
  $("#progress").hidden = true;
  $("#outcome").textContent = "";
  go.textContent = data.action;
  go.type = "submit";
  allowSync();
}

$$("[data-scenario]").forEach((chip) =>
  chip.addEventListener("click", () => {
    pressOnly($$("[data-scenario]"), chip);
    showScenario(chip.dataset.scenario);
  }),
);
confirmForm.addEventListener("input", allowSync);
confirmForm.addEventListener("submit", (event) => {
  event.preventDefault();
  if (go.dataset.again) {
    delete go.dataset.again;
    showScenario(scenario);
    return;
  }
  if (go.disabled) return;
  go.disabled = true;
  $("#progress").hidden = false;
  run = setTimeout(() => {
    $("#progress").hidden = true;
    $("#outcome").textContent = SCENARIOS[scenario].done;
    go.textContent = "Start over";
    go.dataset.again = "yes";
    go.disabled = false;
  }, 1700);
});
$$("[data-scenario]").forEach((chip) => chip.addEventListener("click", () => delete go.dataset.again));
showScenario("normal");

/* Directions */

const MODES = {
  up: {
    sentence: "Documents\\Thesis on this PC is sent up to University /Thesis.",
    consequence: "Files you remove on this PC move to the Drive trash, after you say so.",
  },
  down: {
    sentence: "University /Thesis is brought down to Documents\\Thesis on this PC.",
    consequence: "Files removed in the drive move to the Recycle Bin, after you say so.",
  },
  two: {
    sentence: "Documents\\Thesis and University /Thesis are kept in step both ways.",
    consequence: "A file changed on both sides is kept twice, and one copy gets a .conflict number.",
  },
};
const TIMINGS = {
  manual: { up: "Binbo only looks when you ask.", down: "Binbo only looks when you ask.", two: "Binbo only looks when you ask." },
  hourly: {
    up: "Checked every hour while Binbo is running. Anything to remove waits for your review.",
    down: "Checked every hour while Binbo is running. Replacing or removing a file here waits for your review.",
    two: "Checked every hour. Only new files travel alone; replacing or removing waits for your review.",
  },
  daily: {
    up: "Checked once a day while Binbo is running. Anything to remove waits for your review.",
    down: "Checked once a day while Binbo is running. Replacing or removing a file here waits for your review.",
    two: "Checked once a day. Only new files travel alone; replacing or removing waits for your review.",
  },
};
let mode = "up";
let schedule = "manual";

function showMode() {
  $("#flow").dataset.mode = mode;
  $("#sentence").textContent = MODES[mode].sentence;
  $("#consequence").textContent = MODES[mode].consequence;
  $("#timing").textContent = TIMINGS[schedule][mode];
}

const modes = $$("[data-mode].mode");
function pickMode(button) {
  mode = button.dataset.mode;
  pressOnly(modes, button, "aria-checked");
  modes.forEach((item) => (item.tabIndex = item === button ? 0 : -1));
  showMode();
}
modes.forEach((button, index) => {
  button.addEventListener("click", () => pickMode(button));
  button.addEventListener("keydown", (event) => {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const next = modes[(index + step + modes.length) % modes.length];
    pickMode(next);
    next.focus();
  });
});
$$("[data-schedule]").forEach((chip) =>
  chip.addEventListener("click", () => {
    schedule = chip.dataset.schedule;
    pressOnly($$("[data-schedule]"), chip);
    showMode();
  }),
);
showMode();

/* Tray */

const PAIRS = [
  ["Documents\\Thesis", "University, one-way up"],
  ["Pictures\\Camera", "Personal, two-way"],
  ["D:\\Handover", "Work, one-way down"],
];
const TRAY = {
  "in-step": { status: "All pairs in step", pairs: [["In step", "good"], ["In step", "good"], ["In step", "good"]] },
  syncing: { status: "Syncing 1 pair", pairs: [["Syncing 63%", "run"], ["In step", "good"], ["In step", "good"]] },
  review: { status: "1 pair needs your review", pairs: [["In step", "good"], ["Review", "warn"], ["In step", "good"]] },
  problem: { status: "1 pair could not sync", pairs: [["In step", "good"], ["In step", "good"], ["Failed", "bad"]] },
  paused: { status: "Paused. Nothing syncs until you resume.", pairs: [["Paused", "plain-tone"], ["Paused", "plain-tone"], ["Paused", "plain-tone"]] },
};
let beforePause = "in-step";

function showTray(state) {
  if (state !== "paused") beforePause = state;
  const data = TRAY[state];
  const buttons = $$("[data-state]");
  pressOnly(buttons, buttons.find((button) => button.dataset.state === state));
  $("#tray").classList.toggle("paused", state === "paused");
  $("#tray-status").textContent = data.status;
  $("#tray-icon").src = `/assets/tray/${state}.svg`;
  $("#pause-all").textContent = state === "paused" ? "Resume" : "Pause all";
  $("#sync-all").disabled = state === "paused";
  $("#tray-pairs").innerHTML = PAIRS.map(([path, where], index) => {
    const [label, tone] = data.pairs[index];
    return `<li><div><b>${path}</b><b class="${tone}">${label}</b></div><small>${where}</small>${tone === "run" ? '<div class="meter"><i></i></div>' : ""}</li>`;
  }).join("");
}

$$("[data-state]").forEach((button) => button.addEventListener("click", () => showTray(button.dataset.state)));
$("#pause-all").addEventListener("click", () => showTray($("#tray").classList.contains("paused") ? beforePause : "paused"));
$("#sync-all").addEventListener("click", () => {
  showTray("syncing");
  setTimeout(() => $("#tray").classList.contains("paused") || showTray("in-step"), 2200);
});
showTray("syncing");

/* The cabinet */

const cabinet = $("#cabinet");
const folders = $$(".folder");
const roomy = matchMedia("(min-width: 1001px)");

// Folders only stack when each one fits on the screen, or its end could never be read.
function stack() {
  cabinet.classList.toggle("stacked", roomy.matches);
  const fits = folders.every((folder) => {
    const body = folder.querySelector(".folder-body");
    return body.scrollHeight <= body.clientHeight + 1;
  });
  if (!fits) cabinet.classList.remove("stacked");
  mark();
}

// The folder on top gets its drive's solid color, like the active tab in the app.
function mark() {
  const line = innerHeight * 0.45;
  let current = null;
  for (const folder of folders) {
    const box = folder.getBoundingClientRect();
    if (box.top < line && box.bottom > 120) current = folder;
  }
  folders.forEach((folder) => folder.classList.toggle("current", folder === current));
  const id = current?.previousElementSibling.id;
  for (const link of $$(".nav a")) {
    link.setAttribute("aria-current", String(link.hash === `#${id}`));
  }
}

addEventListener("scroll", mark, { passive: true });
addEventListener("resize", stack);
document.fonts.ready.then(stack);
stack();

/* Checksum */

$("#copy-sha").addEventListener("click", async (event) => {
  try {
    await navigator.clipboard.writeText($("#sha").textContent);
    event.target.textContent = "Copied";
  } catch {
    getSelection().selectAllChildren($("#sha"));
    event.target.textContent = "Selected";
  }
});
