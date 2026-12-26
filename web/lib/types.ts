export type Names = Record<string, string>;
export type Health = { database: boolean; online: boolean; shards: number | null; age: number | null };
export type Site = {
  brand: string; lang: "en" | "ar"; invite: string; health: Health;
  commands: { name: string; text: string }[]; username: string | null; csrf: string | null;
};
export type Shell = {
  id: string; name: string; icon: string | null; brand: string; username: string; csrf: string;
  manage: boolean; moderate: boolean; support: boolean;
};
export type Channel = { id: string; name: string; type: number; parent: string | null };
export type Role = { id: string; name: string; color: number };
export type Picks = { channels: Channel[]; roles: Role[] };

type FieldBase = { key: string; label: string };
export type Field = FieldBase & (
  | { kind: "toggle"; value: boolean }
  | { kind: "line" | "para"; max: number; value: string }
  | { kind: "int"; min: number; max: number; value: number }
  | { kind: "color"; value: number }
  | { kind: "channel"; types: number[]; value: string }
  | { kind: "channels"; types: number[]; value: string[] }
  | { kind: "role"; value: string }
  | { kind: "roles" | "users"; value: string[] }
  | { kind: "choice"; choices: { value: string; label: string }[]; value: string }
);
export type Form = { module: string; title: string; revision: number; fields: Field[] };

export type Case = { number: number; kind: string; target: string; actor: string; reason: string; status: string; at: number };
export type Overview = {
  health: Health; names?: Names; cases?: Case[]; problems?: string[];
  guild: { name: string; icon: string | null; banner: string | null; members: number | null; online: number | null; roles: number };
  tickets?: { open: number; unclaimed: number; response: number | null; daily: { at: number; count: number }[] };
  modules?: { module: string; on: boolean }[];
  steps?: { types: boolean; panels: boolean; logs: boolean; moderators: boolean };
};
export type ApplicationForm = {
  id: number; revision: number; title: string; description: string; accent: number; questions: string[]; channel: string; review_channel: string;
  reviewer_roles: string[]; accept_role: string | null; cooldown_days: number; enabled: boolean;
};
export type Applications = {
  names: Names; picks: Picks; forms: ApplicationForm[];
  list: { id: number; form: number; user: string; answers: [string, string][]; status: string; decision: string; at: number }[];
};
export type Ticket = {
  id: number; number: number; type: number; opener: string; status: string; priority: number; claimed_by: string | null; at: number;
  waiting: "staff" | "member"; tags: string[];
};
export type Reply = { id: number; name: string; body: string };
export type Tickets = {
  list: Ticket[]; types: { id: number; name: string }[]; names: Names; manage: boolean; replies: Reply[]; days: number; duty: string[]; me: string;
  team: { opened: number; closed: number; reopened: number; response: number | null; response_slow: number | null; resolution: number | null; rating: number | null; ratings: number; satisfied: number };
  stats: { user: string; claimed: number; closed: number; rating: number | null; ratings: number; response: number | null }[];
  blocks: { user: string; reason: string; at: number }[];
};
export type TicketDetail = {
  id: number; number: number; status: string; priority: number; type: string; at: number; opener: string; claimed_by: string | null;
  answers: [string, string][]; close_reason: string | null; rating: number | null; rating_comment: string | null; participants: string[];
  waiting: "staff" | "member"; tags: string[]; closed_by: string | null; asked: boolean; thread: boolean; links: number; close_due: number | null; reopened: number;
  types: { id: number; name: string }[]; past: { id: number; number: number; status: string; at: number; rating: number | null }[];
  messages: { id: string; bot: boolean; at: string; author: string; text: string; files: number }[] | null; names: Names;
  notes: { author: string; body: string; at: number }[]; events: { actor: string; text: string; at: number }[]; replies: Reply[];
};
export type TicketType = {
  id: number; revision: number; name: string; description: string; category: string; staff_roles: string[]; log_channel: string | null;
  accent: number; questions: string[]; enabled: boolean; max_open: number; cooldown: number; inactivity: number; retention: number;
  options: TypeOptions;
};
export type TypeOptions = {
  claim_mode: string; welcome: string; channel_name: string; ping: boolean; hours_from: string; hours_to: string; utc_offset: number; days: number[];
  hours_strict: boolean; member_close: boolean; close_on_leave: boolean; dm: boolean; save_transcript: boolean; keep_images: boolean;
  review_channel: string | null; low_rating: number; delete_hours: number; anonymous: boolean; thread_channel: string | null; auto_assign: boolean;
};
export type Panel = { id: number; revision: number; title: string; body: string; accent: number; types: number[]; channel: string; buttons: boolean };
export type Panels = { form: Form; types: TicketType[]; panels: Panel[]; rules: KeywordRule[]; picks: Picks };
export type KeywordRule = { id: number; type_id: number; words: string[]; channels: string[]; action: string; priority: number | null; tag: string; enabled: boolean; revision: number };
export type Cases = { list: Case[]; names: Names; key: string };
export type Reports = {
  names: Names;
  reports: { id: number; revision: number; number: number; reporter: string; target: string; reason: string; evidence: string; status: string; notes: string; at: number }[];
  appeals: { id: number; revision: number; case: number; kind: string; user: string; statement: string; status: string; notes: string; decision: string }[];
};
export type Protection = {
  problems: string[]; names: Names; form: Form; picks: Picks;
  incidents: { at: number; kind: string; actor: string; detail: string; response: string; simulated: boolean }[];
};
export type Automod = { rules: { id: string; name: string; enabled: boolean; ours: boolean }[]; picks: Picks };
export type RolePanel = { id: number; revision: number; title: string; body: string; roles: string[]; multiple: boolean; channel: string };
export type Roles = { form: Form; panels: RolePanel[]; picks: Picks };
export type Levels = {
  form: Form; picks: Picks; names: Names; top: { user: string; xp: number }[]; weekly: { user: string; xp: number }[];
  rewards: { level: number; role: string }[]; badges: { id: number; name: string; description: string; metric: string; threshold: number }[];
};
export type Giveaways = {
  form: Form; picks: Picks; list: { id: number; prize: string; status: string; entries: number; ends_at: number; drawn: string[] }[];
};
export type Suggestions = {
  form: Form; picks: Picks; names: Names;
  list: { id: number; number: number; body: string; status: string; author: string; up: number; down: number; note: string }[];
};
export type History = {
  names: Names; list: { module: string; revision: number; actor: string; at: number; changes: { field: string; before: unknown; after: unknown }[] }[];
};
export type Single = { form: Form; picks: Picks };
export type General = { forms: Form[]; picks: Picks };
