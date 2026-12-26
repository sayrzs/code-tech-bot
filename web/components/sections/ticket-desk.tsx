"use client";

import { ArrowLeft, Download, Lock, Paperclip, Send, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ActionForm, useAction } from "@/components/action";
import { Avatar, Card, Fold, Person, priorities, Status, Tag, Time, Waiting } from "@/components/bits";
import { Confirm, NumberField, Select, Text } from "@/components/fields";
import { HaloToggleGroup } from "@/components/ui/halo-toggle-group";
import { useT } from "@/lib/i18n";
import type { TicketDetail } from "@/lib/types";
import { cn } from "@/lib/utils";

export function TicketDesk({ guild, data }: { guild: string; data: TicketDetail }) {
  const t = useT();
  const run = useAction();
  const router = useRouter();
  const act = (name: string) => `/api/guilds/${guild}/actions/ticket.${name}`;
  const hidden = { id: data.id };
  const open = data.status === "open";

  // Follow the conversation. Fields keep what is typed in them.
  useEffect(() => {
    if (!open) return;
    const timer = setInterval(() => { if (!document.hidden) router.refresh(); }, 6000);
    return () => clearInterval(timer);
  }, [open, router]);

  const button = (name: string, label: string, kind = "") => <ActionForm path={act(name)} hidden={hidden}><button className={cn("btn w-full", kind)}>{label}</button></ActionForm>;
  const facts: [string, ReactNode][] = [
    [t("Opened by", "فتحها"), <Person key="o" id={data.opener} names={data.names} />],
    [t("Assignee", "المسؤول"), data.claimed_by ? <Person key="a" id={data.claimed_by} names={data.names} /> : t("Unclaimed", "غير مستلمة")],
    [t("Opened", "فتحت"), <Time key="t" at={data.at} />],
    ...(data.closed_by ? [[t("Closed by", "أغلقها"), <Person key="c" id={data.closed_by} names={data.names} />] as [string, ReactNode]] : []),
    ...(data.reopened ? [[t("Reopened", "أعيد فتحها"), data.reopened] as [string, ReactNode]] : []),
    ...(data.asked && data.close_due ? [[t("Closes", "تغلق"), <Time key="d" at={data.close_due} relative />] as [string, ReactNode]] : []),
  ];

  return (
    <>
      <div className="mb-6 flex flex-wrap items-center gap-3">
        <Link href={`/guilds/${guild}/tickets`} aria-label={t("Back to tickets", "العودة إلى التذاكر")} className="btn btn-ghost btn-sm px-2"><ArrowLeft className="flip size-4" /></Link>
        <h1 className="display text-[1.75rem]"><span dir="auto">{data.type}</span> <span className="text-muted-foreground tabular-nums">#{data.number}</span></h1>
        {open ? <Waiting on={data.waiting} /> : <Status value={data.status} />}
        {data.tags.map((tag) => <Tag key={tag}>{tag}</Tag>)}
        <span className="ms-auto flex items-center gap-1.5 text-sm text-muted-foreground"><Download aria-hidden className="size-4" />{t("Transcript", "نسخة المحادثة")}
          {["html", "txt", "md"].map((format) => <a key={format} href={`/api/guilds/${guild}/tickets/${data.id}/transcript?format=${format}`} download className="btn btn-sm px-2.5 uppercase">{format}</a>)}
        </span>
      </div>
      <div className="grid items-start gap-4 lg:grid-cols-[minmax(0,1fr)_20rem]">
        <div className="grid gap-4">
          <section className="panel animate-rise overflow-hidden">
            {data.answers.length > 0 && (
              <dl className="grid gap-3 border-b bg-foreground/[0.02] p-5 text-sm">
                {data.answers.map(([question, answer], i) => <div key={i}><dt dir="auto" className="text-muted-foreground">{question}</dt><dd dir="auto" className="mt-0.5 whitespace-pre-line wrap-break-word">{answer}</dd></div>)}
              </dl>
            )}
            {data.messages ? <Chat guild={guild} data={data} messages={data.messages} /> : (
              <p className="p-8 text-center text-sm text-muted-foreground">{t("The channel is closed. The transcript holds the conversation.", "القناة مغلقة. تجد المحادثة في النسخة المحفوظة.")}</p>
            )}
          </section>
          <Card title={<span className="flex items-center gap-2"><Lock aria-hidden className="size-4 text-warn" />{t("Staff notes", "ملاحظات الطاقم")}</span>} action={<span className="text-xs text-muted-foreground">{t("Never posted to Discord", "لا تنشر في Discord")}</span>}>
            <ul className="mb-4 grid gap-2 empty:hidden">
              {data.notes.map((n, i) => (
                <li key={i} className="rounded-xl bg-warn/[0.07] px-4 py-3 text-sm">
                  <div className="mb-1 flex items-center justify-between gap-3"><Person id={n.author} names={data.names} /><Time at={n.at} relative /></div>
                  <p dir="auto" className="whitespace-pre-line wrap-break-word">{n.body}</p>
                </li>
              ))}
            </ul>
            <ActionForm path={act("note")} hidden={hidden} clears className="flex items-end gap-2">
              <textarea name="note" aria-label={t("New note", "ملاحظة جديدة")} placeholder={t("Add a note for the team", "أضف ملاحظة للفريق")} rows={1} maxLength={1500} required className="field field-sizing-content max-h-40 resize-none" />
              <button className="btn">{t("Add", "أضف")}</button>
            </ActionForm>
          </Card>
        </div>
        <div className="grid gap-4">
          <section className="panel animate-rise p-5">
            <dl className="grid gap-3.5 text-sm">
              {facts.map(([label, value]) => <div key={label} className="flex min-h-6 items-center justify-between gap-4"><dt className="text-muted-foreground">{label}</dt><dd className="min-w-0">{value}</dd></div>)}
              {data.close_reason && <div><dt className="text-muted-foreground">{t("Close reason", "سبب الإغلاق")}</dt><dd dir="auto" className="mt-1">{data.close_reason}</dd></div>}
              {data.rating !== null && <div><dt className="text-muted-foreground">{t("Rating", "التقييم")}</dt><dd className="mt-1">{data.rating} / 5 <span dir="auto" className="text-muted-foreground">{data.rating_comment}</span></dd></div>}
            </dl>
            <p className="label mt-5">{t("Priority", "الأولوية")}</p>
            <HaloToggleGroup
              className="w-full [&>div]:w-full [&_button]:px-1" value={String(data.priority)}
              onValueChange={(level) => void run(act("priority"), new URLSearchParams({ id: String(data.id), priority: level }))}
              items={priorities(t).map((label, i) => ({ value: String(i), label }))}
            />
            <div className="mt-5 grid gap-2">
              {open && !data.claimed_by && button("claim", t("Claim ticket", "استلم التذكرة"), "btn-main")}
              {open && data.claimed_by && button("release", t("Release claim", "ألغ الاستلام"))}
              {data.status === "closed" && button("reopen", t("Reopen ticket", "أعد فتح التذكرة"), "btn-main")}
            </div>
            {open && (
              <ActionForm path={act("close")} hidden={hidden} className="mt-4 border-t pt-2">
                <Text name="reason" label={t("Reason for closing", "سبب الإغلاق")} max={500} required />
                <button className="btn mt-1 w-full">{t("Close ticket", "أغلق التذكرة")}</button>
              </ActionForm>
            )}
            {open && (
              <Fold summary={data.asked ? t("Asked the member to confirm", "طلب من العضو التأكيد") : t("Ask if it is solved", "اسأل إن حلت المشكلة")}>
                <ActionForm path={act("ask")} hidden={hidden} clears className="grid gap-3">
                  <Text name="reason" label={t("What was done", "ما الذي تم")} max={500} required />
                  <NumberField name="hours" label={t("Close after silent hours, 0 waits", "الإغلاق بعد ساعات صمت، 0 ينتظر")} value={24} min={0} max={336} />
                  <button className="btn btn-sm justify-self-start">{t("Ask the member", "اسأل العضو")}</button>
                </ActionForm>
              </Fold>
            )}
            {data.status === "closed" && (
              <Fold summary={t("Delete channel", "حذف القناة")}>
                <ActionForm path={act("delete")} hidden={hidden} className="grid gap-3"><Confirm /><button className="btn btn-bad">{t("Delete", "حذف")}</button></ActionForm>
              </Fold>
            )}
          </section>
          {open && (
            <section className="panel animate-rise px-5 py-2">
              <Fold summary={<>{t("People", "المشاركون")}<span className="text-muted-foreground tabular-nums">{data.participants.length + 1}</span></>}>
                <ul className="mb-2 grid gap-1 text-sm">
                  {data.participants.map((user) => (
                    <li key={user} className="flex items-center justify-between"><Person id={user} names={data.names} />
                      <ActionForm path={act("remove")} hidden={{ ...hidden, user }}><button aria-label={t("Remove", "إزالة")} className="btn btn-ghost btn-sm px-2"><X className="size-4" /></button></ActionForm>
                    </li>
                  ))}
                </ul>
                <ActionForm path={act("add")} hidden={hidden} clears><Text name="user" label={t("User ID to add", "معرف المستخدم للإضافة")} numeric required /><button className="btn btn-sm">{t("Add", "أضف")}</button></ActionForm>
              </Fold>
              <Fold summary={t("Transfer to another agent", "تحويل إلى زميل")}>
                <ActionForm path={act("transfer")} hidden={hidden} clears><Text name="user" label={t("User ID", "معرف المستخدم")} numeric required /><button className="btn btn-sm">{t("Transfer", "تحويل")}</button></ActionForm>
              </Fold>
              {data.types.length > 0 && (
                <Fold summary={t("Move to another type", "نقل إلى نوع آخر")}>
                  <ActionForm path={act("move")} hidden={hidden} className="grid gap-3"><Select name="type" label={t("The new type's team takes over", "يتولاها فريق النوع الجديد")} options={data.types.map((x) => ({ value: String(x.id), label: x.name }))} value={String(data.types[0]!.id)} /><button className="btn btn-sm justify-self-start">{t("Move", "نقل")}</button></ActionForm>
                </Fold>
              )}
              {data.past.some((x) => x.status === "open") && (
                <Fold summary={t("Merge a duplicate", "دمج تذكرة مكررة")}>
                  <ActionForm path={act("merge")} hidden={hidden} className="grid gap-3"><Select name="into" label={t("Close this one and continue in", "أغلق هذه وتابع في")} options={data.past.filter((x) => x.status === "open").map((x) => ({ value: String(x.number), label: `#${x.number}` }))} /><button className="btn btn-sm justify-self-start">{t("Merge", "دمج")}</button></ActionForm>
                </Fold>
              )}
              <Fold summary={t("Tags", "الوسوم")}>
                <ActionForm path={act("tags")} hidden={hidden}><Text name="tags" label={t("Separated by commas", "تفصلها فواصل")} value={data.tags.join(", ")} max={200} /><button className="btn btn-sm">{t("Save tags", "احفظ الوسوم")}</button></ActionForm>
              </Fold>
              <Fold summary={t("Rename channel", "إعادة تسمية القناة")}>
                <ActionForm path={act("rename")} hidden={hidden} clears><Text name="name" label={t("Channel name", "اسم القناة")} max={90} required /><button className="btn btn-sm">{t("Rename", "إعادة تسمية")}</button></ActionForm>
              </Fold>
            </section>
          )}
          <ShareCard act={act} id={data.id} links={data.links} />
          {data.past.length > 0 && (
            <Card title={t("Earlier tickets", "تذاكر سابقة")}>
              <ul className="-my-1 grid gap-1 text-sm">
                {data.past.map((x) => <li key={x.id}><Link href={`/guilds/${guild}/tickets/${x.id}`} className="flex items-center gap-3 rounded-lg px-2 py-1.5 transition-colors hover:bg-foreground/[0.05]"><span className="text-muted-foreground tabular-nums">#{x.number}</span><Status value={x.status} />{x.rating !== null && <span className="text-xs text-muted-foreground">{x.rating} / 5</span>}<span className="ms-auto"><Time at={x.at} relative /></span></Link></li>)}
              </ul>
            </Card>
          )}
          <Card title={t("Timeline", "السجل الزمني")}>
            <ol className="relative grid gap-4 before:absolute before:inset-y-2 before:start-[3px] before:w-px before:bg-border">
              <AnimatePresence initial={false}>
                {data.events.map((e, i) => (
                  <motion.li key={i} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} className="relative ps-5 text-sm">
                    <span aria-hidden className="absolute start-0 top-1.5 size-[7px] rounded-full bg-brand ring-4 ring-card" />
                    <span className="first-letter:uppercase">{e.text}</span> <span dir="auto" className="text-muted-foreground">{data.names[e.actor] ?? e.actor}</span>
                    <div><Time at={e.at} relative /></div>
                  </motion.li>
                ))}
              </AnimatePresence>
            </ol>
          </Card>
        </div>
      </div>
    </>
  );
}

function ShareCard({ act, id, links }: { act: (name: string) => string; id: number; links: number }) {
  const t = useT();
  const [url, setUrl] = useState("");
  const [copied, setCopied] = useState(false);
  return (
    <section className="panel animate-rise px-5 py-2">
      <Fold summary={<>{t("Public transcript link", "رابط عام للمحادثة")}{links > 0 && <span className="text-xs text-warn">{links} {t("active", "فعال")}</span>}</>}>
        <p className="mb-3 text-sm text-muted-foreground">{t("Anyone with the link can read the whole conversation without signing in. Staff notes are not in it.", "يستطيع كل من لديه الرابط قراءة المحادثة كاملة دون تسجيل دخول. لا تظهر فيها ملاحظات الطاقم.")}</p>
        <ActionForm path={act("share")} hidden={{ id }} onSaved={(result) => { setUrl(result.url ?? ""); setCopied(false); }} className="flex items-end gap-2">
          <div className="flex-1"><Select name="days" label={t("Works for", "يعمل لمدة")} value="7" options={["1", "7", "30"].map((value) => ({ value, label: `${value} ${t("days", "أيام")}` }))} /></div>
          <button className="btn">{t("Make link", "أنشئ رابطا")}</button>
        </ActionForm>
        {url && (
          <div className="mt-3 flex gap-2">
            <input readOnly value={url} dir="ltr" aria-label={t("Link, shown once", "الرابط، يظهر مرة واحدة")} onFocus={(event) => event.target.select()} className="field h-10 py-0" />
            <button type="button" className="btn" onClick={() => void navigator.clipboard.writeText(url).then(() => setCopied(true))}>{copied ? t("Copied", "نسخ") : t("Copy", "انسخ")}</button>
          </div>
        )}
        {links > 0 && <ActionForm path={act("unshare")} hidden={{ id }} onSaved={() => setUrl("")} className="mt-3"><button className="btn btn-bad btn-sm">{t("Turn off all links", "أوقف كل الروابط")}</button></ActionForm>}
      </Fold>
    </section>
  );
}

function Chat({ guild, data, messages }: { guild: string; data: TicketDetail; messages: NonNullable<TicketDetail["messages"]> }) {
  const t = useT();
  const list = useRef<HTMLOListElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const last = messages.at(-1)?.id;
  useLayoutEffect(() => { list.current?.scrollTo({ top: list.current.scrollHeight }); }, [last]);
  const shown = messages.filter((m) => m.text || m.files);
  return (
    <>
      <ol ref={list} aria-label={t("Conversation", "المحادثة")} aria-live="polite" tabIndex={0} className="flex max-h-[30rem] flex-col gap-5 overflow-y-auto p-5">
        <AnimatePresence initial={false}>
          {shown.map((m) => (
            <motion.li key={m.id} layout="position" initial={{ opacity: 0, y: 16, scale: 0.97 }} animate={{ opacity: 1, y: 0, scale: 1 }} transition={{ type: "spring", stiffness: 400, damping: 30 }} className="flex gap-3 text-sm">
              <Avatar name={m.author} className="size-8" />
              <div className="min-w-0">
                <b dir="auto" className="font-medium">{m.author}</b>{m.bot && <span className="ms-1.5 rounded bg-foreground/10 px-1 text-[10px]">APP</span>}
                <p dir="auto" className="mt-0.5 whitespace-pre-line text-foreground/80 wrap-break-word">{m.text}</p>
                {m.files > 0 && <p className="mt-1 flex items-center gap-1.5 text-xs text-muted-foreground"><Paperclip aria-hidden className="size-3.5" />{m.files} {t("attachments", "مرفقات")}</p>}
              </div>
            </motion.li>
          ))}
        </AnimatePresence>
      </ol>
      <ActionForm path={`/api/guilds/${guild}/actions/ticket.reply`} hidden={{ id: data.id }} clears className="border-t p-3">
        {data.replies.length > 0 && (
          <div className="mb-2 flex gap-1.5 overflow-x-auto">
            {data.replies.map((r) => (
              <button key={r.id} type="button" onClick={() => { if (box.current) { box.current.value = r.body; box.current.focus(); } }} className="h-7 shrink-0 rounded-full border px-3 text-xs text-muted-foreground transition-colors hover:border-brand/40 hover:text-foreground">{r.name}</button>
            ))}
          </div>
        )}
        <div className="flex items-end gap-2">
          <textarea
            ref={box} name="body" required rows={1} maxLength={1800} aria-label={t("Reply", "الرد")} placeholder={t("Reply in the ticket channel", "رد في قناة التذكرة")} className="field field-sizing-content max-h-48 resize-none"
            onKeyDown={(event) => { if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) event.currentTarget.form?.requestSubmit(); }}
          />
          <button className="btn btn-main" aria-label={t("Send reply", "أرسل الرد")}><Send aria-hidden className="flip size-4" /></button>
        </div>
      </ActionForm>
    </>
  );
}
