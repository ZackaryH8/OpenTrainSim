import type { ReactNode } from "react";

import { pageMeta } from "../meta";
import { DISCORD, file, REPO } from "../project";

export const meta = () =>
  pageMeta(
    "/file-formats/",
    "Train Simulator Classic file formats: GeoPcDx, TgPcDx, bin",
    "What the file types in Train Simulator Classic (RailWorks) hold and how to open them: .bin, .GeoPcDx, .TgPcDx, .XSec, .dav, .ap and others.",
  );

const spec = (name: string) => file(`tsc-spec/specs/formats/${name}.md`);

type Row = { name: string; href: string; holds: ReactNode; open?: ReactNode };

// Checked against the specs and, for the commands, by running the game's own serz64.exe on a file of each type.
const SERZ: Row[] = [
  {
    name: ".bin",
    href: spec("bin-blueprint"),
    holds: (
      <>
        Blueprints, which describe an engine, a wagon, a signal and so on. Also{" "}
        <a href={spec("bin-route")}>route tiles and track</a>, and{" "}
        <a href={spec("bin-scenario")}>scenarios</a>. The few in <code>data/font</code> are{" "}
        <a href={spec("nsbfont")}>fonts</a>, a different format.
      </>
    ),
  },
  {
    name: ".GeoPcDx",
    href: spec("geopcdx"),
    holds: (
      <>
        3D models: the shapes, materials, named parts and detail levels. The game’s{" "}
        <code>ConvertToGEO</code> makes them from <code>.IGS</code> files.
      </>
    ),
  },
  {
    name: ".TgPcDx",
    href: spec("tgpcdx"),
    holds: (
      <>
        Textures, mostly DXT-compressed, with their smaller copies. The XML has the picture as raw
        data, so it is no use for viewing. The game’s <code>ConvertToTG</code> makes them from{" "}
        <code>.ace</code> files.
      </>
    ),
  },
  {
    name: ".XSec",
    href: spec("xsec"),
    holds: "Outlines that are swept along a line to make track, roads, platforms, walls and wires.",
  },
  {
    name: ".proxybin",
    href: spec("proxy"),
    holds: (
      <>
        Which sounds play, when, how loud and at what pitch. The <code>.proxyxml</code> beside it has
        the same data as text.
      </>
    ),
  },
];

const OTHERS: Row[] = [
  {
    name: ".ap",
    href: spec("ap"),
    holds: "An archive of a product’s or route’s files.",
    open: "It is an ordinary ZIP file. Open it with any ZIP program.",
  },
  {
    name: ".dav",
    href: spec("dav"),
    holds: "Sounds.",
    open: (
      <>
        It is a <code>.wav</code> with every byte XORed with <code>0x7B</code>. Do that again to get
        the <code>.wav</code> back.
      </>
    ),
  },
  {
    name: ".lua, .out, .luac",
    href: spec("luac-out"),
    holds: "Scripts for trains, signals and scenarios.",
    open: (
      <>
        <code>.lua</code> is text. The other two are compiled Lua 5.0.
      </>
    ),
  },
  {
    name: ".dcsv",
    href: spec("dcsv"),
    holds: "Curves, such as pulling force against speed, and lists of vehicle numbers.",
    open: "It is XML. Open it with a text editor.",
  },
  {
    name: ".ban",
    href: spec("ban"),
    holds: "Animations for the named parts of a model, such as levers, doors and wheels.",
    open: "A format of its own. The layout is in the spec.",
  },
  {
    name: ".lan",
    href: spec("lan"),
    holds: "Text in one language, for the menus, a route or a scenario.",
    open: "A format of its own. The layout is in the spec.",
  },
  {
    name: "Blueprints.pak",
    href: spec("blueprints-pak"),
    holds: (
      <>
        Copies of a product’s blueprint <code>.bin</code> files, kept together so they load faster.
      </>
    ),
    open: "A format of its own, but it holds nothing the product’s own files don’t.",
  },
];

function Formats({ caption, rows }: { caption: string; rows: Row[] }) {
  const opens = rows.some((row) => row.open);
  return (
    <table className="formats">
      <caption>{caption}</caption>
      <thead>
        <tr>
          <th scope="col">File</th>
          <th scope="col">What it holds</th>
          {opens && <th scope="col">How to open it</th>}
        </tr>
      </thead>
      <tbody>
        {rows.map(({ name, href, holds, open }) => (
          <tr key={name}>
            <th scope="row">
              <a href={href}>{name}</a>
            </th>
            <td>{holds}</td>
            {opens && <td>{open}</td>}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export default function FileFormats() {
  return (
    <>
      <div className="panel">
        <div className="wrap title">
          <h1>Train Simulator Classic file formats</h1>
          <p className="lead">
            What the game’s files hold and how to open them. OpenTrainSim has to read them to run
            the game’s content, so we wrote down how they work.
          </p>
        </div>
      </div>

      <section className="wrap split" aria-labelledby="serz">
        <h2 id="serz">Opening them with serz</h2>
        <div>
          <p>
            Most of the game’s data is in one binary format, whatever the file is called. If the
            first four letters in the file are <code>SERZ</code>, the <code>serz64.exe</code> in your{" "}
            <code>RailWorks</code> folder can turn it into XML:
          </p>
          <pre>
            <code>serz64.exe Thing.GeoPcDx /xml:Thing.xml</code>
          </pre>
          <p>
            And back again. It only writes files that end in <code>.bin</code>, so rename the result
            afterwards:
          </p>
          <pre>
            <code>serz64.exe Thing.xml /bin:Thing.bin</code>
          </pre>
          <p>
            Work on copies and keep the originals: when we turned an <code>.XSec</code> into XML and
            back, some numbers came out rounded to six digits. The binary format itself is in{" "}
            <a href={file("tsc-spec/specs/serz.md")}>the SERZ spec</a>.
          </p>
        </div>
      </section>

      <section className="wrap" aria-label="File types">
        <p className="note">Each name links to the full spec.</p>
        <Formats caption="Files serz can open" rows={SERZ} />
        <Formats caption="Other files" rows={OTHERS} />
      </section>

      <section className="wrap split" aria-labelledby="trust">
        <h2 id="trust">How far to trust this</h2>
        <div>
          <p>
            We worked this out ourselves. It does not come from Dovetail Games. Most of the specs are
            still drafts, and they say what they were checked against and what we don’t know.
          </p>
          <p>
            Some add-on packs scramble the shapes in their models. Those files still turn into XML,
            but the shapes come out as noise.
          </p>
          <p>
            The less common types are in{" "}
            <a href={`${REPO}/tree/master/tsc-spec/specs/formats#readme`}>the full list</a>. Found a
            mistake? <a href={DISCORD}>Tell us on Discord</a> or{" "}
            <a href={`${REPO}/issues`}>on GitHub</a>.
          </p>
        </div>
      </section>
    </>
  );
}
