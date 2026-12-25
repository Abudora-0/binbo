import type { Account, Entry } from "../../api/rclone";
import { Dialog, type DialogWork } from "../../components/Dialog";
import { DriveBadge } from "../../components/DriveBadge";
import { SERVICES, serviceName, type ServiceName } from "../../drives";
import { displayName } from "../../files";
import { plural } from "../../format";

const NAMED = 5;

interface Props extends DialogWork {
  entries: Entry[];
  /** The drives holding any of them. */
  places: Account[];
}

export function TrashDialog({ entries, places, ...work }: Props) {
  const rest = entries.length - NAMED;
  return (
    <Dialog
      title={entries.length > 1 ? `Move ${entries.length} items to trash?` : "Move to trash?"}
      submitLabel="Move to trash"
      tone="trash"
      {...work}
    >
      <ul className="trash-names">
        {entries.slice(0, NAMED).map((entry, index) => (
          <li key={index}>
            <strong>{displayName(entry)}</strong>
            {entry.isDir && " and everything inside it"}
          </li>
        ))}
        {rest > 0 && <li className="muted">and {plural(rest, "more item")}</li>}
      </ul>
      <ul className="trash-places">
        {places.map((place) => (
          <li key={place.id}>
            <DriveBadge account={place} />
            <span className="muted">{trashNote(place)}</span>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}

function trashNote(place: Account) {
  if (place.provider === "backblaze") return "Hidden in the bucket, not deleted";
  const { trashDays } = SERVICES[place.provider as ServiceName];
  return `${serviceName(place)} trash${trashDays ? ` · kept ${trashDays} days` : ""}`;
}
