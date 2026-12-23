/** The shape of a list, while the real one is on its way. */
export function Placeholder() {
  return (
    <div className="placeholder" role="status" aria-label="Loading">
      {Array.from({ length: 6 }, (_, index) => (
        <div key={index} className="placeholder-row">
          <span />
          <span />
          <span />
        </div>
      ))}
    </div>
  );
}
