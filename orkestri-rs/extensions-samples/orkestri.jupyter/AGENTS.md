Jupyter notebook cells linked to you show in `orkestri list` as `Linked: <cell> (cell: <every cell of its
pipeline>)`. Cells linked one after another make a pipeline: they share one Python kernel (variables flow down the
chain) and run in link order. Reach any cell of a pipeline linked to you by its name:

- `orkestri see "Load"`: its place in the pipeline, its code and its last outputs (a picture as the path of a PNG).
- `orkestri cell new "Clean" --after "Load" "df = df.dropna()"` makes a cell under "Load", linked to you and chained
  after it (in the middle of a pipeline, between "Load" and the cell it fed); without `--after` it starts a pipeline of
  its own beside you. `--file code.py` takes the code from a file.
- `orkestri cell edit "Clean" --file clean.py` (or `"code"`) replaces its code.
- `orkestri cell run "Clean"` runs it and waits (5 min at most): its outputs, or the error with its traceback.
- `orkestri cell run --pipeline "Load"` runs every cell of the pipeline in order and stops at an error.
- `orkestri cell read "Clean"`: its code and last outputs.

The kernel is the Python 3.12 with ipykernel the extension brings, unless the person chose a Python of the computer
in a cell's menu. A package the code needs goes into that kernel: a cell with `%pip install pandas`,
then `import pandas` works at once (no restart). The person sees every cell, its code and its outputs on the canvas.
