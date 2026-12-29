### D468. What is done to a text among shapes

- **Context:** a text among the shapes of a composition of nodes stays a text ([D456](D456-texts-of-a-composition-of-nodes-stand-in-space.md)), so the tools that change outlines had nothing to change: a text that was grown, outlined, cut or copied was drawn as it was.
- **Decision:** each of these tools works on the picture of the text. `sExpand` takes the most or the least within a disc, which is what moving an outline out or in with round corners gives; `sOutline` is what that leaves between the text grown and the text shrunk; `sBoolean` mattes one picture with the other; `sDuplicate` draws the picture again at each step, as it was at another frame where the file says so; and `Switch` shows the one its number is nearest to.
- **Alternatives considered:** turning the text into outlines at import. It would be nearer by the fraction of a px that a picture's edge blurs, and the text could no longer be edited, which is what the import is for.
- **Also:** an outline here grows to the left of the way it runs. The import now asks which way that is, so a star shrinks where the file says it shrinks.
