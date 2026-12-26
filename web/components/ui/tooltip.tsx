"use client";

// Follows https://boringui.dev/docs/tooltip: spring entrance, inverted bubble, shared delay.
import { Tooltip as Base } from "@base-ui/react/tooltip";
import type { ReactElement, ReactNode } from "react";

export const TooltipProvider = ({ children }: { children: ReactNode }) => <Base.Provider delay={200}>{children}</Base.Provider>;

export function Tooltip({ content, side = "top", disabled, children }: {
  content: ReactNode; side?: "top" | "bottom" | "inline-end"; disabled?: boolean; children: ReactElement;
}) {
  return (
    <Base.Root disabled={disabled}>
      <Base.Trigger render={children as ReactElement<Record<string, unknown>>} />
      <Base.Portal>
        <Base.Positioner side={side} sideOffset={8} className="z-50">
          <Base.Popup className="origin-(--transform-origin) rounded-lg bg-foreground px-2 py-1 text-xs font-medium text-background transition-[transform,opacity] duration-200 ease-[cubic-bezier(.3,1.5,.5,1)] data-ending-style:scale-90 data-ending-style:opacity-0 data-starting-style:scale-90 data-starting-style:opacity-0">
            {content}
          </Base.Popup>
        </Base.Positioner>
      </Base.Portal>
    </Base.Root>
  );
}
