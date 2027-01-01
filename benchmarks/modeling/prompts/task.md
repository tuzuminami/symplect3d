# Task: {title}

{brief}

Units are metres. Z points up and the front faces -y.

## Conditions that a script checks

{conditions}

Objects are found by name. An object called `part` or `part_...` belongs to that part.
Extra pieces need a name that starts with `detail_`. A ground plane at z = 0 is added
unless you add an object called `ground`, which must stay flat and below z = 0.005.
Every other object must be a closed solid without open edges, also the `detail_` ones.

## What a person judges

{owner}

## Fixed cameras

{views}

Lighting and final pictures are rendered for: {rendered}. The image above shows the
reference silhouette and form of every view, built from the numbers alone. It has no
material and no wear beyond what the task states.

## Tools

- `check` runs the file and returns its log and the scripted conditions, without pictures.
- `preview` does the same and returns one picture: a neutral grey view of your shape from
  every fixed camera, and a quick render of your lighting and materials.
- `submit` ends the work if every scripted condition holds. Otherwise it says what fails.

## Limits

At most {minutes} minutes of work, {tokens} tokens without cached ones, and {revisions}
revisions. Every changed file that you run counts as one revision. Work that ends without
an accepted `submit` counts as failed.

## Engine

{engine}
