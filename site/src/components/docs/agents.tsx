import { component$ } from "@builder.io/qwik";

/** Where each agent reads skills, from the table on the page below. */
const TARGETS = [
  { tab: "Claude Code", to: "claude-project" },
  { tab: "Codex and others", to: "project" },
  { tab: "Every project", to: "home" },
];

/**
 * The top of "For agents": the three ways in, as cells. The skill (with a
 * tab per agent), the command line every step runs through, and
 * `llms.txt`, the site's map for a model's context.
 */
export const AgentsStart = component$(() => (
  <section class="agents" aria-label="Ways in" data-pagefind-ignore>
    <div class="agents-cell agents-skill">
      <p class="label">// skill</p>
      <h2>Give your agent the skill</h2>
      <figure class="code code-tabs" data-tabs data-session>
        {/* a terminal session like the Markdown's (content/markdown.ts): its panel, then the terminal */}
        <span class="code-bg" aria-hidden="true" />
        <div class="code-term term">
          <figcaption>
            <span role="tablist" class="code-tablist">
              {TARGETS.map((t, i) => (
                <button
                  key={t.to}
                  type="button"
                  role="tab"
                  id={`agents-tab-${i}`}
                  data-tab={`agent-${t.to}`}
                  aria-controls={`agents-panel-${i}`}
                  aria-selected={i === 0}
                  tabIndex={i === 0 ? 0 : -1}
                >
                  {t.tab}
                </button>
              ))}
            </span>
            <button
              type="button"
              class="code-copy"
              data-copy
              aria-label="Copy the code"
            >
              <svg
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                stroke-width="1.4"
                aria-hidden="true"
              >
                <rect x="5" y="5" width="8.5" height="8.5" rx="1.5" />
                <path d="M10.5 3.5v-.5A1.5 1.5 0 0 0 9 1.5H3A1.5 1.5 0 0 0 1.5 3v6A1.5 1.5 0 0 0 3 10.5h.5" />
              </svg>
            </button>
          </figcaption>
          {TARGETS.map((t, i) => (
            <div
              key={t.to}
              class="code-panel"
              role="tabpanel"
              id={`agents-panel-${i}`}
              aria-labelledby={`agents-tab-${i}`}
              hidden={i !== 0}
            >
              <pre class="shiki plain" style={{ "--last": `${2 + `nakkash skill install --to ${t.to}`.length}` }}>
                <code>
                  <span class="line ln-cmd">
                    nakkash skill install --to {t.to}
                  </span>
                </code>
              </pre>
            </div>
          ))}
        </div>
      </figure>
    </div>
    <a class="agents-cell" href="/docs/reference/cli/">
      <p class="label">// command line</p>
      <h2>Every step is a command</h2>
      <p>
        check, edit, at, render, vary: text in, text out, an exit code an agent
        can branch on.
      </p>
    </a>
    <a class="agents-cell" href="/llms.txt">
      <p class="label">// llms.txt</p>
      <h2>The docs, mapped for a model</h2>
      <p>Every page with what it holds, the skills first, in one plain file.</p>
    </a>
  </section>
));
