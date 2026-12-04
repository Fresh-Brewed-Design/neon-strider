import { Fragment } from "react";

/**
 * Text with a break opportunity after each underscore (`<wbr>`), so a codename wider than its line
 * (CYCLE_REST, OCULAR_IMPLANT, ATROPHY_WARNING at a large text size) breaks at its underscore and
 * never inside a word. It adds no characters: copying, find and screen readers get the text as is.
 */
export function Codename({ text }: { text: string }) {
  const parts = text.split("_");
  return (
    <>
      {parts.map((part, i) => (
        <Fragment key={i}>
          {part}
          {i < parts.length - 1 && (
            <>
              _<wbr />
            </>
          )}
        </Fragment>
      ))}
    </>
  );
}
