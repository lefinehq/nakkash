import { component$, Slot } from "@builder.io/qwik";
import type { Page } from "~/content/page";
import { fill } from "~/components/site/icon";

/** The docs trial's (?dx=1|2) eyebrow glyph per section, on the landing's ice key tile; hidden without a take. */
const GROUP_ICON: Record<string, string> = { guide: "book-open", reference: "terminal-window", design: "bezier-curve", plans: "list-checks" };

const ARROW_L = <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M10 3.5 5.5 8l4.5 4.5" /></svg>;
const ARROW_R = <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M6 3.5 10.5 8 6 12.5" /></svg>;

/**
 * A document: where it sits, its title and status, the body, then the
 * pages before and after it; "On this page" on the right follows the
 * scroll (`behaviour/docs.ts`). A route may put its own block above the body.
 */
export const DocPage = component$((props: { page: Page }) => {
  const page = props.page;
  const toc = page.toc.filter((h) => h.level <= 3);
  return (
    <>
      <main id="content" class="doc">
        <article {...(page.search ? { "data-pagefind-body": "" } : {})}>
          <header class="doc-header">
            {page.group && (
              <p class="label doc-group" data-pagefind-ignore>
                <span class="dg-sl">{"// "}</span>
                <span class="eb-t" aria-hidden="true" dangerouslySetInnerHTML={fill(GROUP_ICON[page.group.toLowerCase()] ?? "stack")} />
                <span class="dg-t">{page.group.toLowerCase()}</span>
              </p>
            )}
            <h1 data-pagefind-meta="title" data-authored>
              {page.title}
            </h1>
            {(page.status || page.date) && (
              <p class="doc-status" data-pagefind-ignore>
                {page.status && <span class={["tag", `status-${page.status.toLowerCase()}`]}>{page.status}</span>}
                {page.date && <time>{page.date}</time>}
              </p>
            )}
          </header>
          {toc.length > 2 && (
            <details class="toc-inline" id="toc-local" data-pagefind-ignore>
              <summary>On this page</summary>
              <TocList toc={toc} />
            </details>
          )}
          <Slot />
          {/* The body is the repository's Markdown; the end marker tells the
              site check where authored text stops and chrome resumes. */}
          <div class="prose" data-prose dangerouslySetInnerHTML={page.html} />
          <template data-prose-end />
        </article>
        <footer class="doc-footer" data-pagefind-ignore>
          <nav class="pager" aria-label="Previous and next">
            {page.prev ? (
              <a class="prev" href={page.prev.route}>
                <span class="label">{ARROW_L} Previous</span>
                <span class="pager-t">{page.prev.title}</span>
              </a>
            ) : (
              <span />
            )}
            {page.next ? (
              <a class="next" href={page.next.route}>
                <span class="label">Next {ARROW_R}</span>
                <span class="pager-t">{page.next.title}</span>
              </a>
            ) : (
              <span />
            )}
          </nav>
          <p class="source-links">
            <a href={page.editUrl}>Edit this page</a>
            <a href={page.sourceUrl}>View the Markdown</a>
            <a href="/llms.txt">llms.txt</a>
          </p>
        </footer>
      </main>
      <aside class="toc" aria-label="On this page" data-pagefind-ignore>
        {toc.length > 0 && (
          <>
            <p class="label">On this page</p>
            <TocList toc={toc} />
          </>
        )}
      </aside>
    </>
  );
});

const TocList = component$((props: { toc: Page["toc"] }) => (
  <ul>
    {props.toc.map((h) => (
      <li key={h.id} class={`level-${h.level}`}>
        <a href={`#${h.id}`} data-authored>
          {h.text}
        </a>
      </li>
    ))}
  </ul>
));
