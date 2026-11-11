export function CardSkeleton() {
  return <div className="card-skel" aria-hidden><div className="skel skel-img" /><div className="skel skel-line" /><div className="skel skel-line short" /></div>;
}
export function RowSkeleton() {
  return <div className="card-skel" style={{ display: 'flex', gap: 12, alignItems: 'center', padding: 14 }}><div className="skel skel-img" style={{ width: 56, height: 72 }} /><div style={{ flex: 1 }}><div className="skel skel-line" /><div className="skel skel-line short" /></div></div>;
}
