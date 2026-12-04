import { Component, type ReactNode } from "react";

/** Keeps a fault in one screen from leaving an empty window. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { fault: string | null }> {
  state = { fault: null as string | null };

  static getDerivedStateFromError(error: unknown) {
    return { fault: String(error) };
  }

  render() {
    if (this.state.fault === null) return this.props.children;
    return (
      <section className="panel crash" role="alert">
        <h1>Something went wrong</h1>
        <p className="muted">{this.state.fault}</p>
        <button className="primary" onClick={() => location.reload()}>Reload</button>
      </section>
    );
  }
}
