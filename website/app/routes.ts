import { index, route, type RouteConfig } from "@react-router/dev/routes";

export default [
  index("routes/home.tsx"),
  route("getting-started", "routes/getting-started.tsx"),
  route("linux", "routes/linux.tsx"),
  route("file-formats", "routes/file-formats.tsx"),
  route("*", "routes/not-found.tsx"),
] satisfies RouteConfig;
