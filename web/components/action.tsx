"use client";

import { AnimatePresence, motion } from "motion/react";
import { useRouter } from "next/navigation";
import { createContext, Fragment, useCallback, useContext, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Outcome = "ok" | "conflict" | "error";
type Notice = { id: number; text: string; bad: boolean; retry?: () => void };
type Result = { ok?: string; error?: string; revision?: number; url?: string };
type Done = (outcome: Outcome, result?: Result) => void;
type Run = (path: string, body: URLSearchParams | FormData, onDone?: Done) => Promise<Outcome>;

const ActionContext = createContext<Run>(async () => "error");
export const useAction = () => useContext(ActionContext);

/** Sends changes with the session token, reports the result and reloads what the page shows. */
export function ActionProvider({ csrf, children }: { csrf: string; children: ReactNode }) {
  const t = useT();
  const router = useRouter();
  const [notice, setNotice] = useState<Notice | null>(null);

  const run: Run = useCallback(
    async (path, body, onDone) => {
      const finish = (outcome: Outcome, text: string, retry?: () => void, result?: Result) => {
        setNotice({ id: Date.now(), text, bad: outcome !== "ok", retry });
        onDone?.(outcome, result);
        return outcome;
      };
      if (body instanceof FormData) body.set("csrf", csrf);
      try {
        const response = await fetch(path, { method: "POST", body, headers: { "x-csrf-token": csrf } });
        const result = (await response.json().catch(() => ({}))) as Result;
        if (response.ok) {
          router.refresh();
          return finish("ok", result.ok ?? t("Done.", "تم."), undefined, result);
        }
        const fallback = t("That did not work.", "لم ينجح ذلك.");
        if (response.status === 401) return finish("error", t("Your session ended. Sign in again.", "انتهت جلستك. سجل الدخول مجددا."));
        return finish(response.status === 409 ? "conflict" : "error", result.error ?? fallback);
      } catch {
        return finish("error", t("No connection. Nothing was lost.", "لا اتصال. لم يضع شيء."), () => void run(path, body, onDone));
      }
    },
    [csrf, router, t],
  );

  useEffect(() => {
    if (!notice || notice.retry) return;
    const timer = setTimeout(() => setNotice(null), notice.bad ? 7000 : 2600);
    return () => clearTimeout(timer);
  }, [notice]);

  return (
    <ActionContext.Provider value={run}>
      {children}
      <div aria-live="polite" className="pointer-events-none fixed inset-x-0 bottom-5 z-50 grid justify-items-center px-4">
        <AnimatePresence mode="popLayout">
          {notice && (
            <motion.div
              key={notice.id}
              initial={{ opacity: 0, y: 24, scale: 0.92 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 12, scale: 0.95 }}
              transition={{ type: "spring", stiffness: 420, damping: 30 }}
              className="pointer-events-auto flex max-w-lg items-center gap-3 rounded-2xl border bg-raised px-4 py-3 text-sm shadow-2xl shadow-black/60"
            >
              <span aria-hidden className={`size-2 shrink-0 rounded-full ${notice.bad ? "bg-bad" : "bg-brand"}`} />
              {notice.text}
              {notice.retry && (
                <button className="btn btn-sm" onClick={notice.retry}>{t("Try again", "حاول مجددا")}</button>
              )}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </ActionContext.Provider>
  );
}

type ActionFormProps = {
  path: string;
  hidden?: Record<string, string | number>;
  /** The revision these values came from. A form being edited keeps its own until it is saved. */
  revision?: number;
  /** Clear the fields after success, for forms that add something. */
  clears?: boolean;
  /** Warn before leaving with unsaved edits. */
  guards?: boolean;
  upload?: boolean;
  onSaved?: (result: Result) => void;
  className?: string;
  children: ReactNode;
};

const Touch = createContext<() => void>(() => {});
/** For controls that are not native inputs: tells the form it has unsaved edits. */
export const useTouch = () => useContext(Touch);

export function ActionForm({ path, hidden, revision, clears, guards, upload, onSaved, className, children }: ActionFormProps) {
  const run = useAction();
  const [busy, setBusy] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [base, setBase] = useState(revision);
  const [round, setRound] = useState(0);
  const form = useRef<HTMLFormElement>(null);

  // Someone else saved: show their values, unless something typed here would be lost.
  if (!dirty && revision !== undefined && base !== undefined && revision > base) {
    setBase(revision);
    setRound(round + 1);
  }

  useEffect(() => {
    if (!guards || !dirty) return;
    const hold = (event: BeforeUnloadEvent) => event.preventDefault();
    addEventListener("beforeunload", hold);
    return () => removeEventListener("beforeunload", hold);
  }, [guards, dirty]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const data = new FormData(form.current!);
    for (const [key, value] of Object.entries(hidden ?? {})) data.set(key, String(value));
    if (base !== undefined) data.set("revision", String(base));
    const body = upload ? data : new URLSearchParams([...data].map(([key, value]) => [key, String(value)]));
    setBusy(true);
    await run(path, body, (outcome, saved) => {
      if (outcome !== "ok") return;
      setDirty(false);
      // Carry on from our own save at once; waiting for the reload made the next save look stale.
      if (base !== undefined) setBase(saved?.revision ?? base + 1);
      onSaved?.(saved ?? {});
      if (clears) setRound((n) => n + 1);
    });
    setBusy(false);
  };

  return (
    <form ref={form} onSubmit={submit} onChange={() => setDirty(true)} aria-busy={busy} data-dirty={dirty || undefined} className={cn("group/form", className)}>
      <fieldset disabled={busy} className="contents">
        <Touch.Provider value={() => setDirty(true)}>
          <Fragment key={round}>{children}</Fragment>
        </Touch.Provider>
      </fieldset>
    </form>
  );
}
