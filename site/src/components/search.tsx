import {
  component$,
  useSignal,
  useOnDocument,
  $,
  type Signal,
  noSerialize,
  type NoSerialize,
} from "@builder.io/qwik";

type Result = { url: string; title: string; excerpt: string };

type Index = {
  init: () => Promise<void>;
  debouncedSearch: (
    query: string,
  ) => Promise<{
    results: {
      data: () => Promise<{
        url: string;
        meta: { title?: string };
        excerpt: string;
        sub_results?: { title: string; url: string; excerpt: string }[];
      }>;
    }[];
  } | null>;
};

/**
 * Search over the static index the build writes into `/pagefind/`. The
 * index is loaded the first time the dialog opens, so pages that never
 * search never download it.
 */
export const Search = component$(() => {
  const dialog = useSignal<HTMLDialogElement>();
  const input = useSignal<HTMLInputElement>();
  const query = useSignal("");
  const results = useSignal<Result[]>([]);
  const state = useSignal<"idle" | "loading" | "missing">("idle");
  const index = useSignal<NoSerialize<Index>>();

  const open = $(async () => {
    dialog.value?.showModal();
    input.value?.focus();
    if (index.value) return;
    try {
      state.value = "loading";
      const path = "/pagefind/pagefind.js";
      const module = (await import(/* @vite-ignore */ path)) as Index;
      await module.init();
      index.value = noSerialize(module);
      state.value = "idle";
    } catch {
      // The index exists only in a built site, not while developing.
      state.value = "missing";
    }
  });

  useOnDocument(
    "keydown",
    $((event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        open();
      } else if (event.key === "/" && !isTyping(event)) {
        event.preventDefault();
        open();
      }
    }),
  );

  const run = $(async (text: string) => {
    query.value = text;
    if (!index.value || text.trim() === "") {
      results.value = [];
      return;
    }
    const found = await index.value.debouncedSearch(text);
    if (!found || query.value !== text) return;
    const data = await Promise.all(found.results.slice(0, 10).map((r) => r.data()));
    // The section that matched best, so a result lands on its heading.
    results.value = data.map((d) => {
      const section = d.sub_results?.[0];
      const title = d.meta.title ?? d.url;
      return {
        url: section?.url ?? d.url,
        title: section && section.title !== title ? `${title} › ${section.title}` : title,
        excerpt: section?.excerpt ?? d.excerpt,
      };
    });
  });

  return (
    <>
      <button class="pill pill-glass search-button" type="button" onClick$={open} aria-label="Search the documentation">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="11" cy="11" r="7" />
          <path d="M20 20l-4-4" />
        </svg>
        <span>Search</span>
        <kbd>⌘K</kbd>
      </button>
      <dialog
        ref={dialog}
        class="search-dialog"
        aria-label="Search the documentation"
        onClick$={(event, element) => {
          if (event.target === element) element.close();
        }}
      >
        <div class="search-panel">
          <input
            ref={input}
            // A plain text field: in a search field the first Escape only
            // clears the text, and the dialog should close on one.
            type="text"
            enterKeyHint="search"
            autoComplete="off"
            placeholder="Search the documentation"
            aria-label="Search the documentation"
            value={query.value}
            onInput$={(_, element) => run(element.value)}
          />
          <Status state={state} query={query} count={results.value.length} />
          <ul class="search-results">
            {results.value.map((r, i) => (
              <li key={i}>
                <a href={r.url}>
                  <strong>{r.title}</strong>
                  <span dangerouslySetInnerHTML={r.excerpt} />
                </a>
              </li>
            ))}
          </ul>
        </div>
      </dialog>
    </>
  );
});

const Status = component$(
  (props: { state: Signal<string>; query: Signal<string>; count: number }) => {
    if (props.state.value === "loading") return <p class="search-status">Loading the index…</p>;
    if (props.state.value === "missing") {
      return <p class="search-status">The search index is written by the build; run the built site to search.</p>;
    }
    if (props.query.value.trim() && props.count === 0) {
      return <p class="search-status">Nothing found.</p>;
    }
    return null;
  },
);

function isTyping(event: KeyboardEvent): boolean {
  const target = event.target as HTMLElement | null;
  return (
    !!target &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.isContentEditable)
  );
}
