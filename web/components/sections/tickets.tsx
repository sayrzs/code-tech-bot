"use client";

import { ChevronDown, Download, Plus, SlidersHorizontal } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { ActionForm } from "@/components/action";
import { Card, duration, Empty, Fold, Person, priorities, Priority, Status, Table, Tag, Time, Waiting } from "@/components/bits";
import { Area, Select, Text } from "@/components/fields";
import { Title } from "@/components/shell";
import { HaloToggleGroup } from "@/components/ui/halo-toggle-group";
import { useT } from "@/lib/i18n";
import type { Ticket, Tickets as Data } from "@/lib/types";
import { cn } from "@/lib/utils";

export function Tickets({ guild, data, query }: { guild: string; data: Data; query: Record<string, string> }) {
  const t = useT();
  const router = useRouter();
  const filtered = ["q", "type", "priority", "assignee", "waiting"].some((key) => query[key]);
  const [more, setMore] = useState(filtered);
  const go = (next: Record<string, string>) => {
    const search = new URLSearchParams(Object.entries({ ...query, ...next }).filter(([, value]) => value));
    router.push(`/guilds/${guild}/tickets?${search}`, { scroll: false });
  };
  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    go(Object.fromEntries([...new FormData(event.currentTarget)].map(([key, value]) => [key, String(value)])));
  };
  return (
    <>
      <Title
        action={
          <div className="flex flex-wrap items-center gap-2">
            <ActionForm path={`/api/guilds/${guild}/actions/duty.set`} hidden={{ on: String(!data.duty.includes(data.me)) }}>
              <button className="btn" title={t("People on duty are given new tickets in turn", "توزع التذاكر الجديدة على من في المناوبة")}><span aria-hidden className={cn("size-2 rounded-full", data.duty.includes(data.me) ? "bg-brand" : "bg-foreground/25")} />{data.duty.includes(data.me) ? t("On duty", "في المناوبة") : t("Go on duty", "ابدأ المناوبة")}</button>
            </ActionForm>
            <HaloToggleGroup
              value={query.status || "all"} onValueChange={(status) => go({ status: status === "all" ? "" : status })}
              items={[{ value: "all", label: t("All", "الكل") }, { value: "open", label: t("Open", "مفتوحة") }, { value: "closed", label: t("Closed", "مغلقة") }]}
            />
            <button type="button" className="btn" aria-expanded={more} onClick={() => setMore(!more)}><SlidersHorizontal aria-hidden className="size-4" />{t("Filter", "تصفية")}{filtered && <span className="size-1.5 rounded-full bg-brand" />}</button>
          </div>
        }
      >
        {t("Tickets", "التذاكر")}
      </Title>
      <AnimatePresence initial={false}>
        {more && (
          <motion.form
            role="search" onSubmit={submit} initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }}
            transition={{ type: "spring", stiffness: 380, damping: 38 }} className="overflow-hidden"
          >
            <div className="mb-4 grid items-end gap-4 rounded-2xl border bg-card p-4 sm:grid-cols-2 lg:grid-cols-[1.4fr_1fr_1fr_1fr_1fr_auto]">
              <label><span className="label">{t("Number, tag, user ID or text", "رقم أو وسم أو معرف أو نص")}</span><input type="search" name="q" defaultValue={query.q} className="field h-10" /></label>
              <Select name="type" label={t("Type", "النوع")} none={t("Any", "الكل")} value={query.type} options={data.types.map((x) => ({ value: String(x.id), label: x.name }))} />
              <Select name="priority" label={t("Priority", "الأولوية")} none={t("Any", "الكل")} value={query.priority} options={priorities(t).map((label, i) => ({ value: String(i), label }))} />
              <Select name="waiting" label={t("Waiting on", "بانتظار")} none={t("Any", "الكل")} value={query.waiting} options={[{ value: "staff", label: t("The team", "الفريق") }, { value: "member", label: t("The member", "العضو") }]} />
              <label><span className="label">{t("Assignee ID", "معرف المسؤول")}</span><input name="assignee" defaultValue={query.assignee} inputMode="numeric" dir="ltr" className="field h-10" /></label>
              <button className="btn btn-main">{t("Apply", "تطبيق")}</button>
            </div>
          </motion.form>
        )}
      </AnimatePresence>
      <Queue guild={guild} data={data} />
      <div className="mt-4 grid items-start gap-4 lg:grid-cols-2">
        <Card
          title={t("Performance", "الأداء")} className="lg:col-span-full"
          action={data.manage && <a href={`/api/guilds/${guild}/tickets/export?days=${data.days}`} download className="btn btn-sm" aria-label={t("Export as a spreadsheet", "تصدير كجدول")}><Download aria-hidden className="size-4" />CSV</a>}
        >
          <HaloToggleGroup className="mb-6" value={String(data.days)} onValueChange={(days) => go({ days })} items={["7", "30", "90"].map((value) => ({ value, label: `${value} ${t("days", "يوما")}` }))} />
          <Performance team={data.team} />
          {data.duty.length > 0 && <p className="mb-5 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm"><span className="text-muted-foreground">{t("On duty now", "في المناوبة الآن")}</span>{data.duty.map((user) => <Person key={user} id={user} names={data.names} />)}</p>}
          {data.stats.length === 0 ? <Empty>{t("Nobody handled a ticket in this period.", "لم يتول أحد تذكرة في هذه الفترة.")}</Empty> : (
            <Table head={[t("Member", "العضو"), t("Claimed", "المستلمة"), t("Closed", "المغلقة"), t("Rating", "التقييم"), t("First response", "أول رد")]}>
              {data.stats.map((s) => (
                <tr key={s.user} className="tabular-nums">
                  <td><Person id={s.user} names={data.names} /></td><td>{s.claimed}</td><td>{s.closed}</td>
                  <td>{s.rating === null ? "-" : `${s.rating.toFixed(1)} / 5 (${s.ratings})`}</td>
                  <td>{s.response === null ? "-" : duration(t, s.response)}</td>
                </tr>
              ))}
            </Table>
          )}
        </Card>
        {data.manage && <DeskTools guild={guild} data={data} />}
      </div>
    </>
  );
}

function Performance({ team }: { team: Data["team"] }) {
  const t = useT();
  const time = (value: number | null) => (value === null ? "-" : duration(t, value));
  const facts: [string, string, string?][] = [
    [t("Opened", "المفتوحة"), String(team.opened), `${team.closed} ${t("closed", "مغلقة")}`],
    [t("Reopened", "أعيد فتحها"), String(team.reopened)],
    [t("First reply, typical", "أول رد، المعتاد"), time(team.response), team.response_slow === null ? undefined : `${t("9 in 10 under", "9 من 10 أقل من")} ${time(team.response_slow)}`],
    [t("Time to close, typical", "مدة الإغلاق، المعتادة"), time(team.resolution)],
    [t("Rating", "التقييم"), team.rating === null ? "-" : `${team.rating.toFixed(1)} / 5`, team.ratings ? `${team.ratings} ${t("ratings", "تقييما")} · ${Math.round((100 * team.satisfied) / team.ratings)}% ${t("satisfied", "راضون")}` : undefined],
  ];
  return (
    <dl className="mb-5 grid grid-cols-2 gap-x-6 gap-y-5 border-b pb-5 sm:grid-cols-3 lg:grid-cols-5">
      {facts.map(([label, value, note]) => <div key={label}><dt className="text-xs text-muted-foreground">{label}</dt><dd className="mt-1 text-xl font-medium tracking-tight tabular-nums">{value}{note && <small className="mt-0.5 block text-xs font-normal tracking-normal text-muted-foreground">{note}</small>}</dd></div>)}
    </dl>
  );
}

/** Grouped rows that open into columns when there is room, after brunodelorence.com's Adaptive list. */
function Queue({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  const open = data.list.filter((x) => x.status !== "closed");
  const groups = [
    ...[3, 2, 1, 0].map((level) => ({ key: `p${level}`, title: priorities(t)[level]!, list: open.filter((x) => x.priority === level) })),
    { key: "closed", title: t("Closed", "مغلقة"), list: data.list.filter((x) => x.status === "closed") },
  ].filter((group) => group.list.length > 0);
  if (groups.length === 0) return <Empty>{t("No tickets match.", "لا توجد تذاكر مطابقة.")}</Empty>;
  return <div className="@container panel animate-rise overflow-hidden p-1.5">{groups.map((group) => <Group key={group.key} guild={guild} data={data} title={group.title} list={group.list} />)}</div>;
}

function Group({ guild, data, title, list }: { guild: string; data: Data; title: string; list: Ticket[] }) {
  const t = useT();
  const [open, setOpen] = useState(true);
  const type = (id: number) => data.types.find((x) => x.id === id)?.name;
  return (
    <section>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-9 w-full items-center gap-2 rounded-xl bg-foreground/[0.04] px-3 text-[13px] font-medium">
        {title}<span className="rounded-md bg-foreground/8 px-1.5 text-xs text-muted-foreground tabular-nums">{list.length}</span>
        <ChevronDown aria-hidden className={cn("ms-auto size-4 text-muted-foreground transition-transform duration-300", !open && "-rotate-90 rtl:rotate-90")} />
      </button>
      <AnimatePresence initial={false}>
        {open && (
          <motion.ul initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 380, damping: 40 }} className="overflow-hidden">
            {list.map((x) => (
              <li key={x.id}>
                <Link href={`/guilds/${guild}/tickets/${x.id}`} className="grid grid-cols-[3rem_minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1 rounded-xl px-3 py-2.5 text-sm transition-colors hover:bg-foreground/[0.05] @3xl:grid-cols-[3rem_minmax(0,1.2fr)_minmax(0,1fr)_7rem_7rem_minmax(0,1fr)_6rem]">
                  <span className="text-muted-foreground tabular-nums">#{x.number}</span>
                  <span className="flex items-center gap-2"><Person id={x.opener} names={data.names} />{x.tags.slice(0, 2).map((tag) => <Tag key={tag}>{tag}</Tag>)}</span>
                  <span dir="auto" className="hidden truncate @3xl:block">{type(x.type)}</span>
                  <span>{x.status === "open" ? <Waiting on={x.waiting} /> : <Status value={x.status} />}</span>
                  <span className="hidden @3xl:block"><Priority value={x.priority} /></span>
                  <span className="col-start-2 truncate text-muted-foreground @3xl:col-auto">
                    <span dir="auto" className="@3xl:hidden">{type(x.type)} · </span>
                    <span dir="auto">{x.claimed_by ? (data.names[x.claimed_by] ?? x.claimed_by) : t("Unclaimed", "غير مستلمة")}</span>
                  </span>
                  <span className="text-end"><Time at={x.at} relative /></span>
                </Link>
              </li>
            ))}
          </motion.ul>
        )}
      </AnimatePresence>
    </section>
  );
}

function DeskTools({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  const act = `/api/guilds/${guild}/actions`;
  const add = (text: string) => <span className="inline-flex items-center gap-2 text-muted-foreground"><Plus aria-hidden className="size-4" />{text}</span>;
  return (
    <>
      <Card title={t("Saved replies", "الردود المحفوظة")}>
        {data.replies.map((r) => (
          <Fold key={r.id} summary={<span dir="auto">{r.name}</span>}>
            <p dir="auto" className="mb-4 text-sm whitespace-pre-line text-muted-foreground">{r.body}</p>
            <ActionForm path={`${act}/reply.delete`} hidden={{ id: r.id }}><button className="btn btn-bad btn-sm">{t("Delete", "حذف")}</button></ActionForm>
          </Fold>
        ))}
        <Fold summary={add(t("New saved reply", "رد محفوظ جديد"))} open={data.replies.length === 0}>
          <ActionForm path={`${act}/reply.save`} clears className="grid gap-4">
            <Text name="name" label={t("Name, used by /ticket reply", "الاسم، يستخدم مع /ticket reply")} max={40} required />
            <Area name="body" label={t("Message", "الرسالة")} max={1800} required />
            <button className="btn btn-main justify-self-start">{t("Save reply", "احفظ الرد")}</button>
          </ActionForm>
        </Fold>
      </Card>
      <Card title={t("Blocked members", "الأعضاء المحظورون من التذاكر")}>
        {data.blocks.map((b) => (
          <div key={b.user} className="flex items-center gap-3 border-b py-2.5 text-sm">
            <Person id={b.user} names={data.names} /><span dir="auto" className="min-w-0 flex-1 truncate text-muted-foreground">{b.reason}</span>
            <ActionForm path={`${act}/block.remove`} hidden={{ user: b.user }}><button className="btn btn-ghost btn-sm">{t("Unblock", "رفع الحظر")}</button></ActionForm>
          </div>
        ))}
        <Fold summary={add(t("Block a member from opening tickets", "امنع عضوا من فتح التذاكر"))}>
          <ActionForm path={`${act}/block.add`} clears className="grid gap-3">
            <Text name="user" label={t("User ID", "معرف المستخدم")} numeric required />
            <Text name="reason" label={t("Reason", "السبب")} max={300} required />
            <button className="btn btn-bad justify-self-start">{t("Block from tickets", "احظر من التذاكر")}</button>
          </ActionForm>
        </Fold>
      </Card>
    </>
  );
}
