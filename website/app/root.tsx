import "@fontsource-variable/archivo/wdth.css";
import "./styles.css";

import type { ReactNode } from "react";
import { Link, Links, Meta, NavLink, Outlet, Scripts, ScrollRestoration } from "react-router";

import { COMPAT, DISCORD, file, REPO } from "./project";

export function Layout({ children }: { children: ReactNode }) {
  return (
    <html lang="en-GB">
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta name="theme-color" content="#f5b51f" />
        <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
        <Meta />
        <Links />
      </head>
      <body>
        {children}
        <ScrollRestoration />
        <Scripts />
      </body>
    </html>
  );
}

export default function Root() {
  return (
    <>
      <a className="skip" href="#content">
        Skip to content
      </a>
      <header className="bar">
        <div className="wrap">
          <Link className="name" to="/">
            <img src="/favicon.svg" alt="" width="34" height="34" />
            OpenTrainSim
          </Link>
          <nav aria-label="Main">
            <NavLink to="/getting-started/">Getting started</NavLink>
            <NavLink to="/linux/">Linux</NavLink>
            <a href={DISCORD}>Discord</a>
            <a href={REPO}>GitHub</a>
          </nav>
        </div>
      </header>
      <main id="content">
        <Outlet />
      </main>
      <footer>
        <div className="wrap">
          <p>
            OpenTrainSim is not affiliated with or endorsed by Dovetail Games or any add-on
            publisher. The trains and routes in the pictures are separately installed game and
            add-on content, and are not included.
          </p>
          <ul>
            <li>
              <a href={DISCORD}>Discord</a>
            </li>
            <li>
              <a href={REPO}>Source code</a>
            </li>
            <li>
              <Link to="/file-formats/">File formats</Link>
            </li>
            <li>
              <a href={COMPAT}>Add-on reports</a>
            </li>
            <li>
              <a href={file("LICENSE.md")}>Licence</a>
            </li>
          </ul>
        </div>
      </footer>
    </>
  );
}
