import { Link } from "react-router";

export const meta = () => [
  { title: "Page not found – OpenTrainSim" },
  { name: "robots", content: "noindex" },
];

export default function NotFound() {
  return (
    <div className="panel">
      <div className="wrap title">
        <h1>There is no page here</h1>
        <p className="lead">
          The address may be mistyped, or the page has moved. <Link to="/">Go to the front page</Link>.
        </p>
      </div>
    </div>
  );
}
