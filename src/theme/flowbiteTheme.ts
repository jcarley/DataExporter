import { createTheme } from "flowbite-react";
import type { ThemeProviderProps } from "flowbite-react";

// The Clean slate look for the Flowbite components the app uses (design 4).
// Slot keys follow node_modules/flowbite-react/dist/components/<Name>/theme.js
// (0.12.17). Complete class literals only, semantic tokens only; the numbered
// Flowbite scales are re-pointed at the tokens in src/index.css as a floor.

export const flowbiteTheme = createTheme({
  button: {
    base: "relative flex items-center justify-center rounded-lg text-center font-medium transition-colors duration-150 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-offset-paper motion-reduce:transition-none",
    // The disabled look lives in the color slots as disabled: variants, because
    // the color slot is merged after this one. The alternative colour also gets
    // aria-disabled: variants so a pending button that must stay focusable
    // (aria-disabled, not disabled) shows the same fog look with no hover change.
    disabled: "pointer-events-none opacity-100",
    color: {
      default:
        "bg-primary text-paper hover:bg-primary-strong focus:ring-primary disabled:border disabled:border-border disabled:bg-fog disabled:text-muted",
      alternative:
        "border border-border bg-paper text-ink hover:bg-wash hover:text-ink focus:ring-primary disabled:bg-fog disabled:text-muted aria-disabled:bg-fog aria-disabled:text-muted aria-disabled:hover:bg-fog aria-disabled:hover:text-muted",
      failure:
        "bg-danger text-paper hover:bg-danger/90 focus:ring-primary disabled:border disabled:border-border disabled:bg-fog disabled:text-muted",
    },
  },
  textInput: {
    field: {
      input: {
        base: "block w-full border focus:outline-none focus:ring-1 disabled:cursor-not-allowed disabled:bg-fog disabled:text-muted disabled:opacity-100",
        colors: {
          gray: "border-control bg-paper text-ink placeholder-muted focus:border-primary focus:ring-primary",
          failure: "border-danger bg-paper text-ink placeholder-muted focus:border-danger focus:ring-2 focus:ring-primary",
        },
        withAddon: {
          off: "rounded-lg",
        },
      },
    },
  },
  select: {
    field: {
      select: {
        base: "block w-full border focus:outline-none focus:ring-1 disabled:cursor-not-allowed disabled:bg-fog disabled:text-muted disabled:opacity-100",
        colors: {
          gray: "border-control bg-paper text-ink placeholder-muted focus:border-primary focus:ring-primary",
          failure: "border-danger bg-paper text-ink placeholder-muted focus:border-danger focus:ring-2 focus:ring-primary",
        },
        withAddon: {
          off: "rounded-lg",
        },
        sizes: {
          sm: "py-2 pl-3 pr-10 text-sm",
        },
      },
    },
  },
  checkbox: {
    base: "h-4 w-4 appearance-none rounded border border-control bg-paper bg-[length:0.55em_0.55em] bg-center bg-no-repeat checked:border-transparent checked:bg-current checked:bg-check-icon focus:outline-none focus:ring-2 focus:ring-offset-2",
    color: {
      default: "text-primary focus:ring-primary ring-offset-paper",
    },
    indeterminate: "border-transparent bg-current bg-dash-icon",
  },
  label: {
    root: {
      base: "text-sm font-medium",
      disabled: "text-muted",
      colors: {
        default: "text-ink",
      },
    },
  },
  helperText: {
    root: {
      base: "mt-0 text-sm",
      colors: {
        gray: "text-muted",
        failure: "text-danger",
      },
    },
  },
  spinner: {
    base: "inline animate-spin text-border motion-reduce:animate-none",
    color: {
      default: "fill-primary",
    },
  },
  alert: {
    base: "flex flex-col gap-2 border p-4 text-sm",
    rounded: "rounded-lg",
    color: {
      failure: "border-danger/20 bg-danger-soft text-danger",
      warning: "border-warning/25 bg-warning-soft text-warning",
      info: "border-primary/20 bg-primary-soft text-primary-strong",
    },
  },
  card: {
    root: {
      base: "flex rounded-xl border border-border bg-paper shadow-none",
      children: "flex h-full flex-col justify-center gap-5 p-8",
    },
  },
});

/**
 * Slots whose Flowbite default must not survive the merge (design 4, marked
 * "replace"). Passed to ThemeProvider next to the theme.
 */
export const flowbiteApplyTheme: ThemeProviderProps["applyTheme"] = {
  textInput: { field: { input: { colors: { failure: "replace" } } } },
  select: { field: { select: { colors: { failure: "replace" }, sizes: { sm: "replace" } } } },
  label: { root: { disabled: "replace" } },
  alert: { color: { failure: "replace", warning: "replace", info: "replace" } },
  card: { root: { base: "replace" } },
};
