/** A filled bar when the share done is known, and a moving one while it is not. */
export function ProgressBar({ percent, label }: { percent: number | null; label: string }) {
  if (percent === null) return <span className="busy-bar" aria-hidden="true" />;
  return (
    <div className="progress">
      <span className="meter" role="progressbar" aria-label={label} aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100}>
        <span style={{ width: `${percent}%` }} />
      </span>
      <strong>{percent}%</strong>
    </div>
  );
}
