// Вигляд з JSX у .js.
export function View(props) {
  const label = props.ok ? "😀" : "no";
  if (props.items && props.items.length) {
    return <ul title="😀">{props.items.map((i) => <li key={i}>{i}</li>)}</ul>;
  }
  return <p>{label}</p>;
}

export const mark = ["😀"].map((s) => s);

test("empty", () => {});
