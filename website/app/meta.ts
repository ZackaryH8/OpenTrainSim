import { SITE } from "./project";

/** The title, description, address and link preview of the page at `path`, such as `/getting-started/`. */
export function pageMeta(path: string, title: string, description: string) {
  return [
    { title },
    { name: "description", content: description },
    { tagName: "link", rel: "canonical", href: SITE + path },
    { property: "og:title", content: title },
    { property: "og:description", content: description },
    { property: "og:type", content: "website" },
    { property: "og:site_name", content: "OpenTrainSim" },
    { property: "og:url", content: SITE + path },
    { property: "og:image", content: `${SITE}/og.jpg` },
    { property: "og:image:width", content: "1280" },
    { property: "og:image:height", content: "720" },
    { property: "og:image:alt", content: "A Class 365 train at Ely station, running in OpenTrainSim." },
    { name: "twitter:card", content: "summary_large_image" },
  ];
}
