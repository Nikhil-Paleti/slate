/** The input or textarea a visible or hidden label names, as mica's TextField draws it. */
export function field<T extends HTMLInputElement | HTMLTextAreaElement = HTMLInputElement>(
  root: ParentNode,
  label: string,
): T {
  const l = [...root.querySelectorAll('label')].find((el) => el.textContent?.trim() === label);
  if (!l) throw new Error(`no field labelled ${label}`);
  return document.getElementById(l.htmlFor) as T;
}
