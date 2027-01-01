import { Link } from "react-router";

import { pageMeta } from "../meta";
import { DISCORD, DOWNLOADS, REPO } from "../project";

export const meta = () =>
  pageMeta(
    "/linux/",
    "Train Simulator Classic on Linux – OpenTrainSim",
    "Drive your Train Simulator Classic routes and trains on Linux with OpenTrainSim, a native program that needs no Proton to run. Early and unfinished.",
  );

export default function Linux() {
  return (
    <>
      <div className="panel">
        <div className="wrap title">
          <h1>Train Simulator Classic routes and trains on Linux</h1>
          <p className="lead">
            The game is made for Windows and runs on Linux through Proton. OpenTrainSim is a separate
            Linux program that reads the game’s files and runs without Proton. It is early, and
            plenty is missing.
          </p>
          <p className="downloads">
            <a href={DOWNLOADS.linux}>Download for Linux (x86-64)</a>
          </p>
        </div>
      </div>

      <section className="wrap split" aria-labelledby="setup">
        <h2 id="setup">Setting it up</h2>
        <div>
          <ol>
            <li>
              Install Train Simulator Classic in Steam. If Steam won’t install it, turn on a Proton
              version in the game’s Properties, under Compatibility.
            </li>
            <li>
              <a href={DOWNLOADS.linux}>Download the archive</a> and unpack it.
            </li>
            <li>
              Run <code>./OpenTrainSim</code>, pick a route, a start and a train, and press Drive.
            </li>
          </ol>
          <p>
            It looks for the game in your Steam libraries, including those of the Flatpak and Snap
            versions of Steam. If it can’t find it, it asks for the <code>RailWorks</code> folder.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="know">
        <h2 id="know">Before you try it</h2>
        <div>
          <p>
            Linux is the system OpenTrainSim is developed on. The download is built on Ubuntu 22.04,
            so older distributions may not start it. You can also{" "}
            <a href={`${REPO}#build-it`}>build it yourself</a>.
          </p>
          <p>Nobody has reported trying it on a Steam Deck. Gamepads are not finished.</p>
          <p>
            Steam locomotives are not supported, and some add-ons don’t work properly. See{" "}
            <Link to="/#state">what works and what doesn’t</Link>, or{" "}
            <a href={DISCORD}>ask on Discord</a>.
          </p>
        </div>
      </section>
    </>
  );
}
