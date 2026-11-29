import { component$, $ } from "@builder.io/qwik";
import { site } from "../../site.config";
import { Search } from "./search";

const toggleTheme = $(() => {
  const root = document.documentElement;
  const dark =
    root.dataset.theme === "dark" ||
    (!root.dataset.theme &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);
  const next = dark ? "light" : "dark";
  root.dataset.theme = next;
  try {
    localStorage.setItem("theme", next);
  } catch {
    // Private windows may refuse storage; the theme still changes.
  }
});

export const SiteHeader = component$(() => {
  return (
    <header class="site-header">
      <a class="brand" href="/">
        <svg viewBox="0 0 32 32" aria-hidden="true">
          <rect width="32" height="32" rx="7" />
          <path d="M9 23V9l14 14V9" />
        </svg>
        <span>{site.name}</span>
      </a>
      <nav class="top-links" aria-label="Site">
        <a href="/docs/">Docs</a>
        <a href="/docs/reference/cli/">CLI</a>
        <a href="/docs/design/scene-format/">Scene format</a>
      </nav>
      <div class="header-tools">
        <Search />
        <button
          class="icon-button theme-toggle"
          type="button"
          aria-label="Switch between light and dark"
          title="Switch between light and dark"
          onClick$={toggleTheme}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M12 3a9 9 0 1 0 0 18V3z" />
            <circle cx="12" cy="12" r="9" />
          </svg>
        </button>
        <a class="icon-button" href={site.repo} aria-label="Source code" title="Source code">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M8 6l-6 6 6 6M16 6l6 6-6 6" />
          </svg>
        </a>
      </div>
    </header>
  );
});
