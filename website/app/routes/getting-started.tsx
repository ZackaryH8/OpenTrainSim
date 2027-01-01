import { pageMeta } from "../meta";
import { DISCORD, DOWNLOADS, file, REPO } from "../project";

export const meta = () =>
  pageMeta(
    "/getting-started/",
    "Install OpenTrainSim on Windows, Linux and macOS",
    "How to download and run OpenTrainSim with your copy of Train Simulator Classic, what happens on the first start, and the driving and camera keys.",
  );

// The same list as the program's own Controls page (KEYS in tsc-engine/crates/viewer/src/ui.rs).
const KEYS: { title: string; keys: [string, string][] }[] = [
  {
    title: "Driving",
    keys: [
      ["A / D", "Throttle and brake"],
      ["W / S", "Reverser"],
      ["T", "Doors on the platform side"],
      ["Tab", "Ask to pass the signal ahead at danger"],
      ["G", "Switch the next points"],
      ["Ctrl + Shift + C", "Couple"],
      ["Click coupling", "Couple, uncouple"],
      ["Mouse", "Work the cab’s controls"],
    ],
  },
  {
    title: "Cameras",
    keys: [
      ["1", "Cab"],
      ["2 / 3", "Outside: front, rear"],
      ["Shift + 2", "Head out of the window"],
      ["4", "Beside the track"],
      ["5", "Passenger"],
      ["6", "Coupling"],
      ["7", "Overhead"],
      ["8", "Free"],
    ],
  },
  {
    title: "Moving the camera",
    keys: [
      ["Right button", "Look round (hold)"],
      ["Wheel", "Zoom"],
      ["Arrows", "Move, turn or change seat"],
      ["Ctrl + arrows", "Tilt, change vehicle"],
      ["Shift", "Faster"],
    ],
  },
  {
    title: "Screen",
    keys: [
      ["Esc", "Pause"],
      ["F1", "Briefing and stops"],
      ["F2", "Save the scenario"],
      ["9", "Route map"],
      ["F3 / F4", "Minimal / full display"],
      ["F5", "Engine data (display off)"],
      ["F11", "Full screen"],
      ["Ctrl + Q", "Quit"],
    ],
  },
];

export default function GettingStarted() {
  return (
    <>
      <div className="panel">
        <div className="wrap title">
          <h1>Installing OpenTrainSim</h1>
          <p className="lead">
            You need Train Simulator Classic installed. OpenTrainSim reads its trains and routes from
            there.
          </p>
        </div>
      </div>

      <section className="wrap split" aria-labelledby="windows">
        <h2 id="windows">Windows</h2>
        <div>
          <p>
            <a href={DOWNLOADS.windows}>Download the zip</a>, unpack it and run{" "}
            <code>OpenTrainSim.exe</code>.
          </p>
          <p>
            The program is not signed, so Windows may show a SmartScreen warning. To go past it,
            choose <b>More info</b>, then <b>Run anyway</b>.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="linux">
        <h2 id="linux">Linux</h2>
        <div>
          <p>
            <a href={DOWNLOADS.linux}>Download the archive</a>, unpack it and run{" "}
            <code>./OpenTrainSim</code>. This is the system it is developed on.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="macos">
        <h2 id="macos">macOS</h2>
        <div>
          <p>
            Nobody has tried this on a Mac yet. Download the zip for{" "}
            <a href={DOWNLOADS.macArm}>Apple silicon</a> or <a href={DOWNLOADS.macIntel}>Intel</a>{" "}
            and unpack it. It is not signed, so run this once in a terminal, in the folder with the
            program:
          </p>
          <pre>
            <code>xattr -d com.apple.quarantine OpenTrainSim</code>
          </pre>
          <p>
            Train Simulator Classic has no macOS version, so you need a copy of
            its <code>RailWorks</code> folder from another computer.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="first">
        <h2 id="first">The first start</h2>
        <div>
          <p>
            It looks for the game through Steam. If it can’t find it, it asks for
            the <code>RailWorks</code> folder. You can change the folder later under Settings.
          </p>
          <p>
            Then pick a route, a start and a train, and press Drive. Some trains need more than the
            throttle to get moving, such as a master key or a reset button, as they do in the
            original.
          </p>
          <p>
            Builds are numbered. When there is a newer one, an update button appears at the top of
            the menu. <a href={`${REPO}/releases`}>All builds are on GitHub</a>.
          </p>
          <p>
            Stuck? <a href={DISCORD}>Ask on Discord</a>.
          </p>
        </div>
      </section>

      <section className="wrap" aria-labelledby="keys">
        <h2 id="keys">Keys</h2>
        <p className="note">
          Driving keys come from the train, so some differ. These are the usual ones.
        </p>
        <div className="keys">
          {KEYS.map(({ title, keys }) => (
            <table key={title}>
              <caption>{title}</caption>
              <tbody>
                {keys.map(([key, does]) => (
                  <tr key={key}>
                    <th scope="row">{key}</th>
                    <td>{does}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ))}
        </div>
      </section>

      <section className="wrap split" aria-labelledby="source">
        <h2 id="source">Building it yourself</h2>
        <div>
          <p>
            You need a recent stable <a href="https://rustup.rs">Rust</a>. The commands are in{" "}
            <a href={`${REPO}#build-it`}>the readme</a>, and every option is in{" "}
            <a href={file("VIEWING.md")}>the viewing guide</a>.
          </p>
        </div>
      </section>
    </>
  );
}
