import { Editor } from "./wasm/brickrail_wasm";
import type {
  EditResponse,
  Layout,
  LayoutChange,
  LayoutCommand,
  Rejection,
  Result,
} from "./types";

/**
 * The host that owns the layout, as the UI sees it. Whether it is the editor
 * in this page or a daemon behind a socket, the UI cannot tell.
 */
export interface Host {
  /**
   * Answers a snapshot of the layout. Every change applied after it, whoever
   * commanded it, reaches `onChanges` in order.
   */
  connect(onChanges: (changes: LayoutChange[]) => void): Promise<Layout>;
  layoutCommand(
    command: LayoutCommand,
  ): Promise<Result<EditResponse, Rejection>>;
}

/** The browser-only deployment: the editor runs in this page. */
export class BrowserHost implements Host {
  private editor = new Editor();
  private onChanges: (changes: LayoutChange[]) => void = () => {};

  async connect(onChanges: (changes: LayoutChange[]) => void): Promise<Layout> {
    this.onChanges = onChanges;
    return JSON.parse(this.editor.layout());
  }

  async layoutCommand(
    command: LayoutCommand,
  ): Promise<Result<EditResponse, Rejection>> {
    const result: Result<EditResponse, Rejection> = JSON.parse(
      this.editor.command(JSON.stringify(command)),
    );
    if ("Ok" in result) this.onChanges(result.Ok.changes);
    return result;
  }
}
