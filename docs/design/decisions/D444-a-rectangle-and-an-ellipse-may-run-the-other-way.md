### D444. A rectangle and an ellipse may run the other way

- **Decision:** `rect` and `ellipse` take `direction`, `clockwise` (the default) or `counterclockwise`, as `star` does. The outline starts at the same point and runs the other way round. The imports map the direction a shape is stored with to it.
- **Why:** a trim draws a line on along its outline, so the direction is what a viewer sees move. It also decides what a `nonzero` fill leaves out of two shapes in one group. The imports reported a reversed one and drew it the usual way round.
- **Not chosen:** writing such a shape as a `path`. Its size and corners could then not be keyed or changed.
