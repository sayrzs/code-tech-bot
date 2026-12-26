"use client";

import { ArrowUp, Plus, Trash2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useRef, useState } from "react";
import { useTouch } from "@/components/action";
import { useT } from "@/lib/i18n";

type Kind = "long" | "short" | "one" | "many" | "file";
type Question = { id: number; label: string; kind: Kind; options: string; optional: boolean };

// One line per question, in the form crates/shared/src/questions.rs reads.
function read(line: string, id: number): Question {
  const [label = "", rule = ""] = line.split("|").map((part) => part.trim());
  const optional = rule.startsWith("optional");
  const [kind, options = ""] = rule.replace(/^optional/, "").trim().split(":").map((part) => part.trim());
  return { id, label, optional, options, kind: (kind || "long") as Kind };
}

function write(q: Question): string {
  const kind = q.kind === "long" ? "" : q.kind === "one" || q.kind === "many" ? `${q.kind}: ${q.options}` : q.kind;
  const rule = `${q.optional ? "optional " : ""}${kind}`.trim();
  const label = q.label.replaceAll("|", " ").trim();
  return rule ? `${label} | ${rule}` : label;
}

export function Questions({ value, most }: { value: string[]; most: number }) {
  const t = useT();
  const touch = useTouch();
  const next = useRef(value.length);
  const [list, setList] = useState(() => value.map(read));
  const change = (to: Question[]) => { setList(to); touch(); };
  const patch = (id: number, part: Partial<Question>) => change(list.map((q) => (q.id === id ? { ...q, ...part } : q)));
  const kinds: Record<Kind, string> = {
    long: t("Long answer", "إجابة طويلة"), short: t("Short answer", "إجابة قصيرة"), one: t("Pick one", "اختيار واحد"), many: t("Pick several", "عدة اختيارات"), file: t("File upload", "رفع ملف"),
  };
  return (
    <fieldset>
      <legend className="label">{t("Questions", "الأسئلة")} <span className="text-muted-foreground tabular-nums">({list.length}/{most})</span></legend>
      <input type="hidden" name="questions" value={list.filter((q) => q.label.trim()).map(write).join("\n")} />
      <ul className="grid gap-2">
        <AnimatePresence initial={false}>
          {list.map((q, index) => (
            <motion.li key={q.id} layout="position" initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }} className="rounded-xl border bg-foreground/[0.03] p-2.5">
              <div className="flex flex-wrap items-center gap-2">
                <input value={q.label} onChange={(event) => patch(q.id, { label: event.target.value })} required maxLength={45} dir="auto" aria-label={`${t("Question", "السؤال")} ${index + 1}`} placeholder={t("What do you want to ask?", "ماذا تريد أن تسأل؟")} className="field h-9 min-w-44 flex-1 py-0" />
                <select value={q.kind} onChange={(event) => patch(q.id, { kind: event.target.value as Kind })} aria-label={t("Answer type", "نوع الإجابة")} className="field h-9 w-auto py-0">
                  {Object.entries(kinds).map(([kind, label]) => <option key={kind} value={kind}>{label}</option>)}
                </select>
                <label className="flex cursor-pointer items-center gap-1.5 px-1 text-[13px] text-muted-foreground"><input type="checkbox" checked={!q.optional} onChange={(event) => patch(q.id, { optional: !event.target.checked })} className="size-4 accent-[var(--brand)]" />{t("Required", "إلزامي")}</label>
                <button type="button" disabled={index === 0} aria-label={t("Move up", "نقل لأعلى")} onClick={() => change(list.with(index - 1, q).with(index, list[index - 1]!))} className="btn btn-ghost btn-sm px-2"><ArrowUp className="size-4" /></button>
                <button type="button" aria-label={t("Remove question", "حذف السؤال")} onClick={() => change(list.filter((x) => x.id !== q.id))} className="btn btn-ghost btn-sm px-2 hover:text-bad"><Trash2 className="size-4" /></button>
              </div>
              {(q.kind === "one" || q.kind === "many") && (
                <input value={q.options} onChange={(event) => patch(q.id, { options: event.target.value })} required dir="auto" aria-label={t("Choices", "الخيارات")} placeholder={t("Choices, separated by commas: PC, Mobile, Console", "خيارات تفصلها فواصل")} className="field mt-2 h-9 py-0" />
              )}
            </motion.li>
          ))}
        </AnimatePresence>
      </ul>
      <button type="button" disabled={list.length >= most} onClick={() => change([...list, { id: next.current++, label: "", kind: "short", options: "", optional: false }])} className="btn btn-sm mt-2"><Plus aria-hidden className="size-4" />{t("Add question", "أضف سؤالا")}</button>
    </fieldset>
  );
}
