// Layout rules for the app's CSS (see CLAUDE.md, Conventions): layout is structural, so a
// stylesheet never sizes text boxes in px, never overrides with !important, never nudges with a
// negative margin and never switches layout at a measured width. A rule that must be broken is
// switched off on that line with a stylelint-disable comment that says why; a disable without a
// reason is itself an error.
const SIZED_IN_PX =
  "/^(width|height|min-width|min-height|max-width|max-height|inline-size|block-size|margin|padding|gap|row-gap|column-gap|font-size|line-height|letter-spacing|top|right|bottom|left|inset|flex|flex-basis|grid-template|grid-auto|translate)/";

export default {
  reportDescriptionlessDisables: true,
  reportNeedlessDisables: true,
  rules: {
    // px is for hairline borders, outlines, shadows and drawn shapes; boxes that hold text are
    // sized in rem, em or ch, or by their content.
    "declaration-property-unit-disallowed-list": { [SIZED_IN_PX]: ["px"] },
    "declaration-no-important": true,
    // A negative margin lines one sibling up with another by hand; share a grid line instead.
    "declaration-property-value-disallowed-list": { "/^margin/": ["/(^|\s)-[\d.]/"] },
    // A width query's number comes from today's labels; wrap intrinsically (lineup.css) instead.
    "at-rule-disallowed-list": ["container"],
    "media-feature-name-disallowed-list": ["width", "min-width", "max-width"],
  },
};
