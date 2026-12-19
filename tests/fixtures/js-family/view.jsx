export function Row({ rows }) {
  return rows.map((r) => (
    <tr key={r.id}>
      {r.ok && <td>{r.name}</td>}
    </tr>
  ));
}

test("renders", () => {
  render(<Row rows={[]} />);
});
