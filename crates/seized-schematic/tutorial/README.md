# Configurator tutorial

The example is a feeder: it takes workpieces from a magazine, moves them on and can inspect them on the way. Its parts
come from libraries, so a project only says which feeder it wants.

Every chapter starts from a file of this folder. They can be done in any order.

| Folder | Holds |
|---|---|
| `models` | The models the chapters start from, and the text blocks of the component list in `models/text` |
| `reference` | The finished libraries, to compare your own with |
| `import` | Files that create projects |
| `jobs` | Job definitions; `input`, `output` and `error` are their folders |

To compare your work with a finished library, open your model and run the command *Compare with reference library* on
the library's file in `reference`. `+` marks what is missing in yours, `-` what yours has in addition, `!` what
differs.

## Chapter 1: The feeder and its variants

**Start:** `models/start.sscm`. **Result:** a project whose components follow one option.

1. Open the model in the configurator. The library `T_Architecture` holds the levels (station, function group, function
   unit, actuator, sensor), `T_Mechatronic` the parts.
2. Create the project `Plant` with the library `T_Mechatronic` and drag `Feeder` onto its mechatronic root. All parts
   are there; `Inspect` and `Discard` are grey.
3. Set the feeder's parameter `InspectAvailable` to true. Both become active, and the X axis gets two more sensors.

## Chapter 2: Placeholders and extension points

**Start:** `models/start.sscm`. **Result:** `reference/T_Mechatronic.sscmx`.

1. In `Feeder`, delete the installed component `Inspect` and add the placeholder `Inspect` for the class `Inspect`,
   number `0..1`.
2. In `Inspect`, replace the installed `OrientationInspector` by an extension point of that class, number `0..1`,
   selection formula `=1`. In `OrientationInspector`, do the same with `PositionSensor` and the class
   `PositionSensorOptical`.
3. Give the feeder's `InspectAvailable` the formula `=this.isExtensionPlaced('Inspect')`: the option now follows what is
   placed.
4. Drag `Inspect` onto the placeholder of a new feeder and update its extension points. The orientation inspector
   and its sensor appear.

## Chapter 3: A component list

**Start:** `models/upgraded.sscm`. **Result:** a text file listing every active actuator and sensor.

1. Look at the text blocks in `models/text`: the list has a loop for its chapters, a chapter one for its lines.
2. The library `T_ComponentList` holds the discipline and one component for each block. The feeder installs the list
   and two chapters; every actuator and sensor installs a line.
3. A line's `Plug` names the chapter's `Socket` it belongs to. Empty the plug of `Valve` and see where its lines go.
4. Create a project with a feeder and run *Generate code* of the discipline `ComponentList`.

## Chapter 4: Projects by import

**Start:** `models/upgraded.sscm`.

1. Import `import/feeder.imx`. The project `Feeder` has Insert, Move and Store, and an empty placeholder `Inspect`.
2. Import `import/feeder-inspect.imx`. The project is replaced; the inspection, its orientation inspector and the
   optical sensor are placed, and `Discard` is active.

## Chapter 5: Jobs

**Start:** `models/upgraded.sscm`; the definitions name it. Start a job server with a worker on the `jobs` folder
(see `docs/job-server.md`):

`seized-schematic-cli job-server --data server --jobs jobs --success output --failed error --results output --autostart`

1. **Import only.** Copy `import/feeder.imx` to `input/1`. The job succeeds, and no file changes.
2. **Export.** Copy `import/feeder.imx` to `input/2`. The job writes `output/export/Feeder.sscmx`. Import it into an
   empty model: the placeholder is empty.
3. **Another input.** Copy `import/feeder-inspect.imx` to `input/2`. The same definition now exports a feeder with
   its inspection.
4. **By a URL.** Open `http://127.0.0.1:8686/jobs/request/4-web.jmx?file=feeder-inspect` and download the result from
   the job's page.
5. **Values in the URL.** Create the model `models/result.sscm`, import the result of step 4 and then
   `reference/T_Actions.sscmx` into it, and save it. Its command `SetFeederMap` writes a map into the feeder. Open
   `http://127.0.0.1:8686/jobs/request/5-map.jmx?EAN=4006381333931&Weight=12.5&MaxSpeed=0.8&MaxFunctiongroups=5&Option=Inspection`:
   in the downloaded result, the feeder's parameter `Order` holds the five values.
