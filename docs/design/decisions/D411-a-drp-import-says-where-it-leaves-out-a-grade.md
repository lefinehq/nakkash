### D411. A `.drp` import says where it leaves out a grade

- **Decision:** a clip or a timeline with a colour grade is named in the import's report, and in the tree that `nakkash inspect` prints. The grade itself is not read.
  - A clip and a timeline keep versions of their grade. The one the project calls active counts. Where none is, any that corrects something does.
  - A version says itself whether it corrects anything (`HasCorrection`).
- **Why:** the report is where a person looks to learn why a scene does not match the film. It listed effects it left out but was silent about grades, so ungraded footage passed for a right import.
- **Evidence:** in the projects at hand, every version that says it corrects nothing holds the same empty nodes, and those of clips with a look applied say they do.
- **Not looked at:** grades of groups of clips, and of a generator in the media.
- **Not now:** reading the grade. It is a tree of nodes in a form that is published nowhere, and no project at hand came with a render to check a reading by.
