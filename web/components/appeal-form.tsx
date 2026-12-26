"use client";

import { ActionForm } from "@/components/action";
import { Card, Empty, kinds, Status } from "@/components/bits";
import { Area, Text } from "@/components/fields";
import { useT } from "@/lib/i18n";

export function AppealForm({ reference, list }: { reference: string; list: { case: number; kind: string; status: string; decision: string }[] }) {
  const t = useT();
  return (
    <div className="mt-8 grid gap-4">
      <Card>
        <ActionForm path="/api/appeals" clears guards className="grid gap-4">
          <Text name="reference" label={t("Case reference from the message you received", "رمز القضية من الرسالة التي وصلتك")} value={reference || undefined} max={64} required />
          <Area name="statement" label={t("Why should this be reconsidered?", "لماذا ينبغي إعادة النظر؟")} rows={6} max={2000} required />
          <button className="btn btn-main justify-self-start">{t("Submit appeal", "أرسل الاستئناف")}</button>
        </ActionForm>
      </Card>
      <Card title={t("Your appeals", "استئنافاتك")}>
        {list.length === 0 && <Empty>{t("You have not submitted any.", "لم ترسل أي استئناف.")}</Empty>}
        <ul className="-my-3 divide-y">
          {list.map((a, i) => <li key={i} className="flex flex-wrap items-center gap-3 py-3 text-sm"><b className="font-medium">{t("Case", "القضية")} #{a.case}</b>{kinds(t)[a.kind]}<Status value={a.status} />{a.decision && <p dir="auto" className="w-full text-muted-foreground">{a.decision}</p>}</li>)}
        </ul>
      </Card>
    </div>
  );
}
