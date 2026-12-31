/** The fields for text that are on the page. */
export const textFields = (): HTMLInputElement[] => [
  ...document.querySelectorAll<HTMLInputElement>("textarea, input:not([type=checkbox], [type=radio], [type=range])"),
];
