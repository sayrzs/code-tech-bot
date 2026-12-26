"use client";

import { Gavel } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { ActionForm } from "@/components/action";
import { Card, Empty, Fold, kinds, Person, Status, Table, Time } from "@/components/bits";
import { Area, Confirm, NumberField, Select, Text } from "@/components/fields";
import { Title } from "@/components/shell";
import { useT } from "@/lib/i18n";
import type { Cases as CasesData, Reports as ReportsData } from "@/lib/types";

export function Cases({ guild, data, query }: { guild: string; data: CasesData; query: Record<string, string> }) {
  const t = useT();
  const router = useRouter();
  const [kind, setKind] = useState("warn");
  const names = kinds(t);
  const options = Object.entries(names).filter(([value]) => value !== "unwarn").map(([value, label]) => ({ value, label }));
  return (
    <>
      <Title>{t("Cases", "القضايا")}</Title>
      <div className="grid gap-4">
        <section key={query.new} className="panel animate-rise px-5 py-2">
          <Fold open={query.new === "1"} summary={<span className="inline-flex items-center gap-2 font-medium"><Gavel aria-hidden className="size-4 text-brand" />{t("Take action on a member", "اتخذ إجراء ضد عضو")}</span>}>
            <ActionForm key={data.list[0]?.number ?? 0} path={`/api/guilds/${guild}/actions/case.create`} hidden={{ key: data.key }} className="grid gap-x-6 gap-y-3 md:grid-cols-2">
              <Select name="kind" label={t("Action", "الإجراء")} options={options} value="warn" onChange={setKind} />
              <Text name="target" label={t("User ID", "معرف المستخدم")} numeric required />
              <Text name="reason" label={t("Reason", "السبب")} max={400} required />
              {kind === "timeout" && <NumberField name="minutes" label={t("Length, minutes", "المدة بالدقائق")} value={60} min={1} max={40320} />}
              <div className="flex flex-wrap items-center justify-between gap-4 md:col-span-full"><Confirm /><button className="btn btn-bad">{t("Apply action", "نفذ الإجراء")}</button></div>
            </ActionForm>
          </Fold>
        </section>
        <Card
          title={t("Record", "السجل")}
          action={
            <form
              role="search" className="flex items-center gap-2"
              onSubmit={(event) => {
                event.preventDefault();
                const search = new URLSearchParams([...new FormData(event.currentTarget)].flatMap(([key, value]) => (value ? [[key, String(value)]] : [])));
                router.push(`/guilds/${guild}/cases?${search}`, { scroll: false });
              }}
            >
              <input name="target" aria-label={t("Member ID", "معرف العضو")} placeholder={t("Member ID", "معرف العضو")} defaultValue={query.target} inputMode="numeric" className="field h-8 w-28 py-0 sm:w-40" />
              <select name="kind" aria-label={t("Action", "الإجراء")} defaultValue={query.kind ?? ""} className="field h-8 w-auto py-0"><option value="">{t("Any", "الكل")}</option>{options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>
              <button className="btn btn-sm">{t("Apply", "تطبيق")}</button>
            </form>
          }
        >
          {data.list.length === 0 ? <Empty>{t("No cases match.", "لا توجد قضايا مطابقة.")}</Empty> : (
            <Table head={["#", t("Action", "الإجراء"), t("Member", "العضو"), t("Moderator", "المشرف"), t("Reason", "السبب"), t("Status", "الحالة"), t("Date", "التاريخ"), ""]}>
              {data.list.map((c) => (
                <tr key={c.number}>
                  <td className="text-muted-foreground tabular-nums">{c.number}</td><td className="whitespace-nowrap">{names[c.kind]}</td>
                  <td><Person id={c.target} names={data.names} /></td><td><Person id={c.actor} names={data.names} /></td>
                  <td dir="auto" className="min-w-48">{c.reason}</td><td><Status value={c.status} /></td><td><Time at={c.at} /></td>
                  <td>
                    {c.kind === "warn" && c.status === "succeeded" && (
                      <ActionForm path={`/api/guilds/${guild}/actions/case.unwarn`} hidden={{ number: c.number }} className="flex gap-2">
                        <input name="reason" required maxLength={400} aria-label={t("Reason for removal", "سبب الإلغاء")} placeholder={t("Reason", "السبب")} className="field h-8 w-28 py-0" />
                        <button className="btn btn-sm">{t("Revoke", "إلغاء")}</button>
                      </ActionForm>
                    )}
                  </td>
                </tr>
              ))}
            </Table>
          )}
        </Card>
      </div>
    </>
  );
}

export function Reports({ guild, data }: { guild: string; data: ReportsData }) {
  const t = useT();
  const act = `/api/guilds/${guild}/actions`;
  const facts = (list: [string, React.ReactNode][]) => (
    <dl className="mb-5 grid gap-3 text-sm">{list.map(([label, value]) => <div key={label}><dt className="text-muted-foreground">{label}</dt><dd dir="auto" className="mt-0.5 whitespace-pre-line wrap-break-word">{value}</dd></div>)}</dl>
  );
  const reviewing = { value: "reviewing", label: t("In review", "قيد المراجعة") };
  // A status the reviewer has not chosen yet is not offered back as a choice.
  const pick = (options: { value: string; label: string }[], value: string) => <Select name="status" label={t("Status", "الحالة")} options={options} value={options.some((o) => o.value === value) ? value : "reviewing"} />;
  return (
    <>
      <Title>{t("Reports and appeals", "البلاغات والاستئنافات")}</Title>
      <div className="grid items-start gap-4 lg:grid-cols-2">
        <Card title={t("Reports", "البلاغات")}>
          {data.reports.length === 0 && <Empty>{t("No reports yet. Members file them with /report.", "لا توجد بلاغات. يرسلها الأعضاء عبر /report.")}</Empty>}
          {data.reports.map((r) => (
            <Fold key={r.id} summary={<><span className="text-muted-foreground tabular-nums">#{r.number}</span><Person id={r.target} names={data.names} /><Status value={r.status} /></>}>
              {facts([[t("Reported by", "المبلغ"), data.names[r.reporter] ?? r.reporter], [t("Reason", "السبب"), r.reason], ...(r.evidence ? [[t("Evidence", "الدليل"), r.evidence] as [string, string]] : [])])}
              <ActionForm path={`${act}/report.review`} hidden={{ id: r.id }} revision={r.revision} guards className="grid gap-4">
                {pick([reviewing, { value: "resolved", label: t("Resolved", "تم الحل") }, { value: "dismissed", label: t("Dismissed", "مرفوض") }], r.status)}
                <Area name="notes" label={t("Staff notes", "ملاحظات الطاقم")} value={r.notes} max={1500} rows={3} />
                <button className="btn btn-main justify-self-start">{t("Save review", "حفظ المراجعة")}</button>
              </ActionForm>
            </Fold>
          ))}
        </Card>
        <Card title={t("Appeals", "الاستئنافات")}>
          {data.appeals.length === 0 && <Empty>{t("No appeals yet.", "لا توجد استئنافات.")}</Empty>}
          {data.appeals.map((a) => (
            <Fold key={a.id} summary={<><span className="text-muted-foreground tabular-nums">#{a.case}</span><span>{kinds(t)[a.kind]}</span><Person id={a.user} names={data.names} /><Status value={a.status} /></>}>
              {facts([[t("Statement", "الإفادة"), a.statement]])}
              <ActionForm path={`${act}/appeal.review`} hidden={{ id: a.id }} revision={a.revision} guards className="grid gap-4">
                {pick([reviewing, { value: "approved", label: t("Approved", "مقبول") }, { value: "denied", label: t("Denied", "مرفوض") }], a.status)}
                <Area name="decision" label={t("Decision shown to the applicant", "القرار الظاهر لمقدم الطلب")} value={a.decision} max={1000} rows={3} />
                <Area name="notes" label={t("Staff notes, never shown to the applicant", "ملاحظات لا تظهر لمقدم الطلب")} value={a.notes} max={1500} rows={3} />
                <button className="btn btn-main justify-self-start">{t("Save decision", "حفظ القرار")}</button>
              </ActionForm>
            </Fold>
          ))}
        </Card>
      </div>
    </>
  );
}
