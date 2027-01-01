import type { ReactNode } from "react";
import { Link } from "react-router";

import cab from "../images/cab.webp";
import ely from "../images/ely.webp";
import menu from "../images/menu.webp";
import { pageMeta } from "../meta";
import { COMPAT, DISCORD, DOWNLOADS, file, REPO, SITE } from "../project";

export const meta = () => [
  ...pageMeta(
    "/",
    "OpenTrainSim: a free engine for Train Simulator Classic",
    "Drive your Train Simulator Classic routes, diesels and electrics in a separate free program for Windows and Linux. Early and unfinished.",
  ),
  // The name search results show for the site.
  { "script:ld+json": { "@context": "https://schema.org", "@type": "WebSite", name: "OpenTrainSim", url: `${SITE}/` } },
];

/** When the two lists below were last checked against the engine’s task notes. Change it with them. */
const CHECKED = { iso: "2026-12-31", text: "31 December 2026" };

const WORKS: [string, ReactNode][] = [
  ["Routes", "Track, scenery, water, signals, level crossings and overhead wires, read from your installed game."],
  ["Diesel and electric trains", "Driven with the keyboard, or with the mouse on the controls in the cab. The train’s own scripts run."],
  ["Scenarios", "Briefings, timed stops, saving and carrying on later. The other trains in a scenario run too, though that is new and hasn’t had much testing."],
  ["Coupling", "Join and split trains with the mouse, a key or the task list."],
  ["Weather and people", "Rain, sleet and snow fall, and passengers wait on platforms and sit in carriages."],
  ["Views", "Cab, passenger, outside, trackside, overhead and free cameras, and a full-screen route map."],
];

const MISSING: [string, ReactNode][] = [
  ["Steam locomotives", "Not supported. The menu leaves them out."],
  ["Weather effects", "No rain on the cab windows and no lightning."],
  ["Sound on Windows and macOS", "It is built in, but has not been tried on either."],
  ["macOS", "There are builds, but nobody has tried one on a Mac yet."],
  ["Clicking the on-screen display", "The mouse works its levers, and most buttons in the classic style. Some buttons still do nothing, and this is new and untried."],
  ["Speed", "The aim is to run faster than the original. We haven’t published any measurements yet, so don’t count on it."],
];

function List({ items }: { items: [string, ReactNode][] }) {
  return (
    <dl>
      {items.map(([name, text]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>{text}</dd>
        </div>
      ))}
    </dl>
  );
}

export default function Home() {
  return (
    <>
      <div className="panel overlapped">
        <div className="wrap title">
          <h1>A new engine for your Train Simulator Classic trains and routes</h1>
          <p className="lead">
            OpenTrainSim is a free, separate program for Windows and Linux, written from scratch in
            Rust, that runs the content you already have installed. It is early, and plenty is
            missing.
          </p>
          <p className="downloads">
            <a href={DOWNLOADS.windows}>Download for Windows</a>
            <a href={DOWNLOADS.linux}>Download for Linux</a>
            <Link to="/getting-started/#macos">macOS (untested)</Link>
          </p>
          <p className="need">
            You need your own installed copy of Train Simulator Classic. No game files are included.
          </p>
        </div>
      </div>

      <figure className="wrap main-picture">
        <img
          src={ely}
          width="1280"
          height="720"
          alt="A Great Northern Class 365 with a yellow front standing at a platform, beside a “Welcome to Ely” sign, a tub of flowers and the station canopy."
        />
        <figcaption>
          A Class 365 at Ely, running in OpenTrainSim. The route is ATS’s Kings Lynn to Kings Cross and the train is by AP. Both are add-ons, installed separately.
        </figcaption>
      </figure>

      <section className="wrap" aria-labelledby="state">
        <h2 id="state">What works, and what doesn’t</h2>
        <p className="note">
          As of <time dateTime={CHECKED.iso}>{CHECKED.text}</time>. Add-ons vary: one train may
          be fine and another broken.
        </p>
        <div className="ledger">
          <div>
            <h3>Works</h3>
            <List items={WORKS} />
          </div>
          <div>
            <h3>Missing or untested</h3>
            <List items={MISSING} />
          </div>
        </div>
      </section>

      <section className="wrap pictures" aria-label="More pictures">
        <figure>
          <img
            src={cab}
            width="1280"
            height="720"
            loading="lazy"
            alt="View from a driver’s cab: the desk with switches and dials, and a platform and track through the windscreen."
          />
          <figcaption>From the cab. The switches and levers can be worked with the mouse.</figcaption>
        </figure>
        <figure>
          <img
            src={menu}
            width="1280"
            height="720"
            loading="lazy"
            alt="The menu, with three columns: route, start and train, and a Drive button."
          />
          <figcaption>The menu lists the routes and trains found in your game folder.</figcaption>
        </figure>
      </section>

      <section className="wrap split" aria-labelledby="questions">
        <h2 id="questions">Questions</h2>
        <div>
          <h3>Do I still need Train Simulator Classic?</h3>
          <p>
            Yes. OpenTrainSim has no routes or trains of its own. It reads them from your installed
            copy of the game.
          </p>
          <h3>Is it free?</h3>
          <p>
            Yes, for noncommercial use. The source code is public, but the licence does not allow
            selling it.
          </p>
          <h3>Does it run on Linux or the Steam Deck?</h3>
          <p>
            It runs on Linux without Proton. Nobody has reported trying it on a Steam Deck.{" "}
            <Link to="/linux/">More about Linux</Link>.
          </p>
          <h3>Will it fix low frame rates or stutter?</h3>
          <p>
            We can’t say yet. Running faster than the original is the aim, but we haven’t published
            any measurements.
          </p>
          <h3>Is it the same as Open Rails?</h3>
          <p>
            No. Open Rails is a different project, for Microsoft Train Simulator content.
            OpenTrainSim is for Train Simulator Classic content.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="try">
        <h2 id="try">Tried an add-on?</h2>
        <div>
          <p>
            Tell us how it went, even if it worked. Each train, route and scenario gets one report,
            with what works, what doesn’t and in which build.
          </p>
          <p>
            <a href={`${COMPAT}/issues?q=is%3Aissue`}>Look through the add-on reports</a> or{" "}
            <a href={`${COMPAT}/issues/new/choose`}>write a new one</a>.
          </p>
          <p>
            For questions, or just to talk about it, <a href={DISCORD}>join the Discord</a>.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="made">
        <h2 id="made">How it is made</h2>
        <div>
          <p>
            We work out how the original behaves, <a href={`${REPO}/tree/master/tsc-spec/specs`}>write
            it down</a>, and then write our own code to do the same. Where we chose to do something
            differently, it is on <a href={file("tsc-engine/DIFFERENCES.md")}>a list</a>. The game’s{" "}
            <Link to="/file-formats/">file formats</Link> have a page of their own.
          </p>
          <p>
            Pull requests are welcome. Start with{" "}
            <a href={file("CONTRIBUTING.md")}>the notes for contributors</a> and{" "}
            <a href={file("tsc-engine/TODO.md")}>the open jobs</a>.
          </p>
        </div>
      </section>

      <section className="wrap split" aria-labelledby="licence">
        <h2 id="licence">Licence</h2>
        <div>
          <p>
            Free to use, change and share for noncommercial purposes. If you pass on a version, or
            run one for other people, its source has to be public under the same terms. Selling it is
            not allowed. <a href={file("LICENSE.md")}>The licence itself</a> is what counts, not this
            summary.
          </p>
        </div>
      </section>
    </>
  );
}
