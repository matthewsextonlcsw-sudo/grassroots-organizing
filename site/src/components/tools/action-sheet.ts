/**
 * The one-page Action Sheet. The form fills in the paper preview as you type.
 * Nothing is sent anywhere; a draft is saved on the device only if the person asks.
 */

const STORAGE_KEY = 'go-action-sheet-v1';

type Fields = Record<string, string>;

function formatDate(value: string): string {
  // value is yyyy-mm-dd from the date input; show it the way people say it
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return value;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return date.toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' });
}

function initActionSheet(): void {
  const form = document.querySelector<HTMLFormElement>('#sheet-form');
  const sheet = document.querySelector<HTMLElement>('#sheet');
  if (!form || !sheet) return;

  const inputs = Array.from(form.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('[data-field]'));
  const keep = document.querySelector<HTMLInputElement>('#keep-sheet');
  const clear = document.querySelector<HTMLButtonElement>('#clear-sheet');
  const printButton = document.querySelector<HTMLButtonElement>('#print-sheet');

  function read(): Fields {
    const fields: Fields = {};
    for (const input of inputs) fields[input.dataset.field ?? ''] = input.value;
    return fields;
  }

  function render(): void {
    const fields = read();
    const groupPlace = [fields.group, fields.place].map((text) => text.trim()).filter(Boolean).join(' — ');
    const values: Fields = { ...fields, 'group-place': groupPlace, date: formatDate(fields.date ?? '') };
    for (const slot of sheet!.querySelectorAll<HTMLElement>('[data-out]')) {
      slot.textContent = (values[slot.dataset.out ?? ''] ?? '').trim();
    }
  }

  function save(): void {
    try {
      if (keep?.checked) window.localStorage.setItem(STORAGE_KEY, JSON.stringify(read()));
      else window.localStorage.removeItem(STORAGE_KEY);
    } catch {
      // storage can be blocked; the tool still works without it
    }
  }

  function restore(): void {
    try {
      const raw = window.localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const saved: unknown = JSON.parse(raw);
      if (typeof saved !== 'object' || saved === null) return;
      for (const input of inputs) {
        const value = (saved as Fields)[input.dataset.field ?? ''];
        if (typeof value === 'string') input.value = value;
      }
      if (keep) keep.checked = true;
    } catch {
      // a broken or blocked draft is simply ignored
    }
  }

  form.addEventListener('submit', (event) => event.preventDefault());
  form.addEventListener('input', () => {
    render();
    save();
  });
  keep?.addEventListener('change', save);
  clear?.addEventListener('click', () => {
    form.reset();
    if (keep) keep.checked = false;
    save();
    render();
    inputs[0]?.focus();
  });
  printButton?.addEventListener('click', () => window.print());

  restore();
  render();
}

initActionSheet();
