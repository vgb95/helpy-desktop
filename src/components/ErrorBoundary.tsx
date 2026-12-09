import { Component, type ErrorInfo, type ReactNode } from "react";
import { RotateCcw } from "lucide-react";
import { t } from "../i18n";
import { HelpyMascot } from "./HelpyMascot";

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  error: Error | null;
}

export class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, error: null };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { hasError: true, error };
  }

  componentDidCatch(_error: Error, _errorInfo: ErrorInfo): void {
    // Error is surfaced calmly through the recovery UI without crashing the WebView.
  }

  private handleRecover = () => {
    this.setState({ hasError: false, error: null });
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    return (
      <main
        data-testid="error-boundary-screen"
        className="helpy-workspace-glow flex min-h-screen items-center justify-center bg-[#FAF9F6] px-4 py-10 text-[#181613] dark:bg-zinc-950 dark:text-zinc-100"
      >
        <div
          data-tauri-drag-region
          className="fixed inset-x-0 top-0 h-10"
          aria-hidden="true"
        />
        <section className="helpy-animate-fade-up w-full max-w-[420px] rounded-3xl border border-[#E8E6E1] bg-white p-8 text-center shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
          <div className="flex justify-center">
            <HelpyMascot mood="thinking" size="lg" showGlow />
          </div>
          <h1 className="mt-5 text-lg font-bold tracking-tight text-[#181613] dark:text-zinc-100">
            {t("errorBoundary.title")}
          </h1>
          <p className="mt-2 text-xs leading-relaxed text-[#6f6c66] dark:text-zinc-400">
            {t("errorBoundary.subtitle")}
          </p>
          {this.state.error?.message && (
            <details className="mt-4 rounded-xl border border-[#E8E6E1] bg-[#FAF9F6] px-3 py-2 text-left text-[11px] text-[#57544f] dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-400">
              <summary className="cursor-pointer font-medium">
                {t("errorBoundary.detailsLabel")}
              </summary>
              <p className="mt-1.5 break-words font-mono text-[11px]">
                {this.state.error.message}
              </p>
            </details>
          )}
          <button
            type="button"
            data-testid="recover-workspace-button"
            onClick={this.handleRecover}
            className="mt-6 inline-flex w-full items-center justify-center gap-2 rounded-xl bg-[#181613] px-4 py-2.5 text-xs font-semibold text-white shadow-xs transition hover:bg-stone-800 dark:bg-indigo-600 dark:hover:bg-indigo-500"
          >
            <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t("errorBoundary.recoverButton")}</span>
          </button>
        </section>
      </main>
    );
  }
}
