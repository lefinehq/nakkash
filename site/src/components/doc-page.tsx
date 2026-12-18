import { component$ } from "@builder.io/qwik";
import type { Page } from "~/content/page";

/** A document: its header, body, contents, and the pages around it. */
export const DocPage = component$((props: { page: Page }) => {
  const page = props.page;
  const toc = page.toc;
  return (
    <>
      <main id="content" class="doc">
        <article {...(page.search ? { "data-pagefind-body": "" } : {})}>
          <header class="doc-header">
            {page.group && <p class="eyebrow">{page.group}</p>}
            <h1 data-pagefind-meta="title" data-authored>
              {page.title}
            </h1>
            {(page.status || page.date) && (
              <p class="doc-status" data-pagefind-ignore>
                {page.status && (
                  <span class={["status", `status-${page.status.toLowerCase()}`]}>
                    {page.status}
                  </span>
                )}
                {page.date && <time>{page.date}</time>}
              </p>
            )}
          </header>
          {toc.length > 2 && (
            <details class="toc-inline" data-pagefind-ignore>
              <summary>On this page</summary>
              <TocList toc={toc} />
            </details>
          )}
          {/* The body is the repository's Markdown; the end marker tells the
              site check where authored text stops and chrome resumes. */}
          <div class="prose" data-prose dangerouslySetInnerHTML={page.html} />
          <template data-prose-end />
        </article>
        <footer class="doc-footer" data-pagefind-ignore>
          <p class="source-links">
            <a href={page.editUrl}>Edit this page</a>
            <a href={page.sourceUrl}>View the source</a>
          </p>
          <nav class="pager" aria-label="Previous and next">
            {page.prev ? (
              <a class="prev" href={page.prev.route}>
                <span>Previous</span>
                {page.prev.title}
              </a>
            ) : (
              <span />
            )}
            {page.next && (
              <a class="next" href={page.next.route}>
                <span>Next</span>
                {page.next.title}
              </a>
            )}
          </nav>
        </footer>
      </main>
      {toc.length > 0 && (
        <aside class="toc" aria-label="On this page">
          <h2>On this page</h2>
          <TocList toc={toc} />
        </aside>
      )}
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
