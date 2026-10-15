// What the page sends back when the user acts (spec/format.md, "Actions").

export type Upload = File;
export type FieldValue = string | number | boolean | string[] | Upload[] | { lat: number; lng: number; accuracy: number };

export type Action =
  | { type: "ask"; text: string; node: string }
  | { type: "submit"; node: string; form: string; button: string; fields: Record<string, FieldValue> };

/** A form's fields, typed by the component each came from. */
export function serialize(form: HTMLFormElement, meta: { node: string; form: string; button: string }): Action {
  const fields: Record<string, FieldValue> = {};
  for (const wrap of Array.from(form.querySelectorAll<HTMLElement>("[data-hui-type]"))) {
    const type = wrap.dataset.huiType!;
    const input = wrap.querySelector<HTMLInputElement>("input:not([type=file]), textarea, select");
    const name = (wrap.querySelector("[name]") as HTMLInputElement | null)?.name;
    if (!name) continue;
    switch (type) {
      case "Slider":
        fields[name] = Number(input?.value ?? 0);
        break;
      case "Switch":
        fields[name] = !!(input as HTMLInputElement)?.checked;
        break;
      case "Checkboxes":
        fields[name] = Array.from(wrap.querySelectorAll<HTMLInputElement>("input:checked")).map((i) => i.value);
        break;
      case "Radio":
        fields[name] = wrap.querySelector<HTMLInputElement>("input:checked")?.value ?? "";
        break;
      case "Camera":
      case "File":
        fields[name] = Array.from(wrap.querySelector<HTMLInputElement>("input[type=file]")?.files ?? []);
        break;
      case "Location": {
        const at = wrap.dataset.location;
        fields[name] = at ? JSON.parse(at) : (input?.value ?? "");
        break;
      }
      case "Scan": {
        const photo = wrap.querySelector<HTMLInputElement>("input[type=file]")?.files;
        fields[name] = input?.value ?? "";
        if (photo?.length) fields[`${name}-photo`] = Array.from(photo);
        break;
      }
      default:
        if (input) fields[name] = input.value;
    }
  }
  return { type: "submit", ...meta, fields };
}
