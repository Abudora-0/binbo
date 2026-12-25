import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { SERVICE_NAMES, SERVICES, serviceSlot, type ServiceName } from "../drives";
import { FolderIcon } from "./FolderIcon";

interface Props {
  value: ServiceName;
  disabled: boolean;
  onChange: (service: ServiceName) => void;
}

/** A dropdown of the services, drawn here because a native one cannot take the theme. */
export function ServiceSelect({ value, disabled, onChange }: Props) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);

  const options = () => [...(list.current?.querySelectorAll<HTMLButtonElement>("[role=option]") ?? [])];

  useEffect(() => {
    if (!open) return;
    options()[SERVICE_NAMES.indexOf(value)]?.focus();
    const outside = (event: PointerEvent) => !root.current?.contains(event.target as Node) && setOpen(false);
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open, value]);

  function close() {
    setOpen(false);
    root.current?.querySelector("button")?.focus();
  }

  function move(event: KeyboardEvent) {
    if (event.key === "Escape") return close();
    if (event.key === "Tab") return setOpen(false);
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const all = options();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(at + step + all.length) % all.length]?.focus();
  }

  return (
    <div className="field service-select" ref={root}>
      <span className="eyebrow" id="service-label">Service</span>
      <button
        type="button"
        className="select-button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-describedby="service-label"
        disabled={disabled}
        onClick={() => setOpen(!open)}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setOpen(true);
          }
        }}
      >
        <Option service={value} />
        <span className="select-caret" aria-hidden="true" />
      </button>
      {open && (
        <div className="select-list" role="listbox" aria-labelledby="service-label" ref={list} onKeyDown={move}>
          {SERVICE_NAMES.map((each) => (
            <button
              key={each}
              type="button"
              role="option"
              aria-selected={each === value}
              onClick={() => {
                onChange(each);
                close();
              }}
            >
              <Option service={each} />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function Option({ service }: { service: ServiceName }) {
  return (
    <>
      <FolderIcon slot={serviceSlot(service)} size={20} />
      <strong>{SERVICES[service].name}</strong>
      <span className="muted">{SERVICES[service].freePlan} free</span>
    </>
  );
}
