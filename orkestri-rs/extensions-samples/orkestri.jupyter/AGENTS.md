A Jupyter notebook linked to you shows in `orkestri list` as `Linked: Notebook (notebook: <its cells in order>)`
("Notebook 2"... for more); a lone cell as `Linked: <cell> (cell)`. A notebook's cells share one Python kernel
(variables flow down the chain) and run in order. `orkestri see "Notebook"` reads every cell; reach any cell of it by
its name:

- `orkestri see "Load"`: its place in the pipeline, its code and its last outputs (a picture as the path of a PNG).
- `orkestri cell new "Clean" --after "Load" "df = df.dropna()"` makes a cell under "Load", linked to you and chained
  after it (in the middle of a pipeline, between "Load" and the cell it fed); without `--after` it starts a pipeline of
  its own beside you. `--file code.py` takes the code from a file.
- `orkestri cell edit "Clean" --file clean.py` (or `"code"`) replaces its code.
- `orkestri cell run "Clean"` runs it and waits (5 min at most): its outputs, or the error with its traceback.
- `orkestri cell run --pipeline "Notebook"` (or any of its cells) runs every cell in order and stops at an error.
- `orkestri cell read "Clean"`: its code and last outputs.

The kernel is the Python 3.12 with ipykernel the extension brings, unless the person chose a Python of the computer
in a cell's menu. A package the code needs goes into that kernel: a cell with `%pip install pandas`,
then `import pandas` works at once (no restart). The person sees every cell, its code and its outputs on the canvas.
