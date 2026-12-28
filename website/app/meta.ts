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
    { property: "og:url", content: SITE + path },
    { property: "og:image", content: `${SITE}/og.jpg` },
    { name: "twitter:card", content: "summary_large_image" },
  ];
}
