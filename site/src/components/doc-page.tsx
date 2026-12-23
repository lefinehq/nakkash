import { component$, Slot } from "@builder.io/qwik";
import type { Page } from "~/content/page";

/**
 * A document, after voidzero.dev's posts (picked 2026-12-20, reports/nakkash-landing/docs-voidzero): the head (the
 * section as a `// GUIDE` eyebrow, the title, the status) across the top; under it the body, then the pages before
 * and after it, and beside the body "On this page", following the scroll (`behaviour/docs.ts`). A route may put its
 * own block above the body. Below 1180 px the list folds into the body's top; on phones it opens from the bar.
 */
export const DocPage = component$((props: { page: Page; hideProse?: boolean }) => {
  const page = props.page;
  const toc = page.toc.filter((h) => h.level <= 3);
  return (
    <main id="content" class="doc">
      <article {...(page.search ? { "data-pagefind-body": "" } : {})}>
        <header class="doc-header">
          {page.group && (
            <p class="doc-group" data-pagefind-ignore>
              // {page.group}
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
        <div class="doc-body">
          {toc.length > 2 && (
            <details class="toc-inline" id="toc-local" data-pagefind-ignore>
              <summary>On this page</summary>
              <TocList toc={toc} />
            </details>
          )}
          <Slot />
          {!props.hideProse && (
            <>
              {/* The body is the repository's Markdown; the end marker tells the
                  site check where authored text stops and chrome resumes. */}
              <div class="prose" data-prose dangerouslySetInnerHTML={page.html} />
              <template data-prose-end />
            </>
          )}
          <footer class="doc-footer" data-pagefind-ignore>
            <nav class="pager" aria-label="Previous and next">
              {page.prev ? (
                <a class="prev" href={page.prev.route}>
                  <span class="label">Previous</span>
                  <span class="pager-t">{page.prev.title}</span>
                </a>
              ) : (
                <span />
              )}
              {page.next ? (
                <a class="next" href={page.next.route}>
                  <span class="label">Next</span>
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
        </div>
        <aside class="toc" aria-label="On this page" data-pagefind-ignore>
          {toc.length > 0 && (
            <>
              <p class="label">// On this page</p>
              <TocList toc={toc} />
            </>
          )}
        </aside>
      </article>
    </main>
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
