<script lang="ts">
  // Ziehbarer Trenner zwischen zwei Bereichen.
  import { startDrag } from "./resize";

  interface Props {
    /** `x`: senkrechter Strich, verstellt Breiten. `y`: waagerechter Strich, verstellt Hoehen. */
    axis: "x" | "y";
    label: string;
    /** Beginn des Ziehens: Gelegenheit, die Ausgangsgroessen festzuhalten. */
    onstart?: () => void;
    /** Versatz in Pixeln seit Beginn des Ziehens. */
    onmove: (delta: number) => void;
    onend?: () => void;
    /** Doppelklick: Standardgroesse wiederherstellen. */
    onreset?: () => void;
  }
  let { axis, label, onstart, onmove, onend, onreset }: Props = $props();
</script>

<div
  class="splitter {axis}"
  role="separator"
  aria-orientation={axis === "x" ? "vertical" : "horizontal"}
  aria-label={label}
  title="Ziehen, um die Größe zu ändern. Doppelklick: Standardgröße."
  onpointerdown={(e) => {
    onstart?.();
    startDrag(e, axis, onmove, onend);
  }}
  ondblclick={onreset}
></div>

<style>
  .splitter {
    position: relative;
    flex: none;
    z-index: 3;
    touch-action: none;
  }
  .splitter::after {
    content: "";
    position: absolute;
    background: var(--line);
    transition: background 0.1s;
  }
  .splitter.x {
    width: 7px;
    cursor: col-resize;
  }
  .splitter.x::after {
    top: 0;
    bottom: 0;
    left: 3px;
    width: 1px;
  }
  .splitter.y {
    height: 7px;
    cursor: row-resize;
  }
  .splitter.y::after {
    left: 0;
    right: 0;
    top: 3px;
    height: 1px;
  }
  .splitter:hover::after,
  .splitter:active::after {
    background: var(--accent);
  }
  .splitter.x:hover::after,
  .splitter.x:active::after {
    left: 2px;
    width: 3px;
  }
  .splitter.y:hover::after,
  .splitter.y:active::after {
    top: 2px;
    height: 3px;
  }
</style>
