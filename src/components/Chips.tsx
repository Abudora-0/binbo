interface Props<T> {
  label: string;
  value: T;
  options: [T, string][];
  onChange: (value: T) => void;
}

/** One choice out of a few, shown side by side. */
export function Chips<T extends string | number>({ label, value, options, onChange }: Props<T>) {
  return (
    <div className="chips" role="group" aria-label={label}>
      {options.map(([option, text]) => (
        <button
          key={option}
          type="button"
          className="chip"
          aria-pressed={option === value}
          onClick={() => onChange(option)}
        >
          {text}
        </button>
      ))}
    </div>
  );
}
