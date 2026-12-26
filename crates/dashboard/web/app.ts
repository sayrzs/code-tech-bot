// Progressive enhancement: every form also works without this file.
const messages = (document.querySelector("#messages") as HTMLElement | null)?.dataset ?? {};
const notice = document.querySelector<HTMLElement>("#notice");
const dirty = new Set<HTMLFormElement>();

function say(text: string, kind: "ok" | "bad" | "", retry?: () => void): void {
  if (!notice) return;
  notice.className = `notice ${kind}`;
  notice.textContent = text;
  if (retry) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = messages.retry ?? "Try again";
    button.addEventListener("click", retry);
    notice.append(" ", button);
  }
  if (kind) notice.scrollIntoView({ block: "nearest" });
}

async function send(form: HTMLFormElement, submitter: HTMLElement | null): Promise<void> {
  const data = new FormData(form);
  const multipart = form.enctype === "multipart/form-data";
  const body = multipart ? data : new URLSearchParams(data as unknown as Record<string, string>);
  const button = submitter instanceof HTMLButtonElement ? submitter : null;
  if (button) button.disabled = true;
  form.setAttribute("aria-busy", "true");
  say(messages.saving ?? "", "");
  try {
    const response = await fetch(form.getAttribute("action") ?? location.href, {
      method: "POST",
      body,
      headers: { "x-requested-with": "fetch", "x-csrf-token": String(data.get("csrf") ?? "") },
    });
    const result = (await response.json().catch(() => ({}))) as { ok?: string; error?: string; redirect?: string };
    if (response.ok) {
      dirty.delete(form);
      say(result.ok ?? "", "ok");
      // Reload so revisions and lists are current, unless other edits would be lost.
      if (dirty.size === 0) location.assign(result.redirect ?? location.href);
      // A message that was sent must not stay in the box, ready to be sent twice.
      else if (/ticket\.(reply|note)$/.test(form.getAttribute("action") ?? "")) form.reset();
    } else {
      // The fields are left as typed so nothing is lost on a conflict or a validation error.
      const extra = response.status === 409 ? ` ${messages.conflict ?? ""}` : "";
      say(`${result.error ?? response.statusText}${extra}`, "bad");
    }
  } catch {
    say(messages.offline ?? "", "bad", () => void send(form, submitter));
  } finally {
    if (button) button.disabled = false;
    form.removeAttribute("aria-busy");
  }
}

for (const form of document.querySelectorAll<HTMLFormElement>("form[data-guard]")) {
  form.addEventListener("input", () => {
    if (!form.querySelector("[name=revision], [name=title], textarea")) return;
    dirty.add(form);
  });
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void send(form, event.submitter);
  });
}

window.addEventListener("beforeunload", (event) => {
  if (dirty.size > 0) event.preventDefault();
});

// Live preview of the card that will be posted.
for (const split of document.querySelectorAll<HTMLElement>(".split")) {
  const card = split.querySelector<HTMLElement>(".card");
  if (card?.dataset.accent) card.style.borderInlineStartColor = card.dataset.accent;
  for (const input of split.querySelectorAll<HTMLInputElement>("[data-preview]")) {
    input.addEventListener("input", () => {
      const slot = input.dataset.preview ?? "";
      if (slot === "accent") {
        if (card) card.style.borderInlineStartColor = input.value;
        return;
      }
      const out = split.querySelector(`[data-out="${slot}"]`);
      if (out) out.textContent = input.value;
    });
  }
  const tabs = split.querySelectorAll<HTMLButtonElement>("[data-tab]");
  for (const tab of tabs) {
    tab.addEventListener("click", () => {
      split.dataset.view = tab.dataset.tab ?? "edit";
      for (const other of tabs) other.setAttribute("aria-pressed", String(other === tab));
    });
  }
}

const menu = document.querySelector<HTMLButtonElement>(".menu");
menu?.addEventListener("click", () => {
  const open = menu.getAttribute("aria-expanded") !== "true";
  menu.setAttribute("aria-expanded", String(open));
  document.body.classList.toggle("nav-open", open);
});

const still = matchMedia("(prefers-reduced-motion: reduce)");

// Morph between two states where the browser can; swap instantly where it cannot.
function morph(update: () => void): void {
  if (!still.matches && "startViewTransition" in document) document.startViewTransition(update);
  else update();
}

// Names set from script because the content security policy forbids inline styles.
for (const element of document.querySelectorAll<HTMLElement>("[data-morph]")) {
  element.style.viewTransitionName = element.dataset.morph ?? "";
}

for (const stage of document.querySelectorAll<HTMLElement>("[data-stage]")) {
  const scenes = stage.querySelectorAll(".scene");
  const steps = stage.querySelectorAll<HTMLButtonElement>("[data-step]");
  const pause = stage.querySelector<HTMLButtonElement>("[data-pause]");
  let current = 0;
  let paused = still.matches;
  const show = (next: number) => {
    current = next;
    morph(() => {
      scenes.forEach((scene, n) => scene.classList.toggle("active", n === next));
      steps.forEach((step, n) => step.setAttribute("aria-pressed", String(n === next)));
    });
  };
  const hold = (value: boolean) => {
    paused = value;
    pause?.setAttribute("aria-pressed", String(value));
  };
  hold(paused);
  steps.forEach((step, n) => step.addEventListener("click", () => { hold(true); show(n); }));
  pause?.addEventListener("click", () => hold(!paused));
  setInterval(() => {
    if (!paused && !document.hidden) show((current + 1) % scenes.length);
  }, 3500);
}

// Picking a saved reply fills the message box so it can be edited before sending.
for (const select of document.querySelectorAll<HTMLSelectElement>("select[data-fill]")) {
  select.addEventListener("change", () => {
    const target = select.form?.querySelector<HTMLTextAreaElement>(`[name="${select.dataset.fill}"]`);
    if (target) target.value = select.selectedOptions[0]?.dataset.body ?? "";
  });
}

const newest = () => document.querySelectorAll(".chat").forEach((chat) => (chat.scrollTop = chat.scrollHeight));
newest();

// Refresh marked regions in place, leaving forms and whatever is being typed alone.
if (document.querySelector("[data-live]")) {
  setInterval(async () => {
    if (document.hidden) return;
    const response = await fetch(location.href).catch(() => null);
    if (!response?.ok || response.redirected) return;
    const fresh = new DOMParser().parseFromString(await response.text(), "text/html");
    const changed: [HTMLElement, HTMLElement][] = [];
    for (const old of document.querySelectorAll<HTMLElement>("[data-live]")) {
      const next = fresh.querySelector<HTMLElement>(`[data-live="${old.dataset.live}"]`);
      if (next && next.innerHTML !== old.innerHTML) changed.push([old, next]);
    }
    if (changed.length) {
      morph(() => {
        changed.forEach(([old, next]) => old.replaceChildren(...next.childNodes));
        newest();
      });
    }
  }, 8000);
}
