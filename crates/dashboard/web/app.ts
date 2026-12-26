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
