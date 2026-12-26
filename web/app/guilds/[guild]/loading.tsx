export default function Loading() {
  return (
    <div aria-hidden className="grid animate-pulse gap-4">
      <div className="h-8 w-48 rounded-lg bg-white/5" />
      <div className="mt-2 h-28 rounded-2xl bg-white/[0.04]" />
      <div className="h-72 rounded-2xl bg-white/[0.04]" />
    </div>
  );
}
