import type { Config } from "@react-router/dev/config";

// Every page is written out as plain HTML when the site is built, so no server is needed.
export default {
  ssr: false,
  prerender: ["/", "/getting-started", "/linux", "/file-formats", "/404"],
} satisfies Config;
