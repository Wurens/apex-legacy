import type { Intro } from "./types";
export function filterIntros(
  intros: Intro[],
  query: string,
  filter: string,
  sort: string,
  currentHash: string | null,
): Intro[] {
  const needle = query.trim().toLocaleLowerCase();
  return intros
    .filter((i) =>
      `${i.title} ${i.season ?? ""}`.toLocaleLowerCase().includes(needle),
    )
    .filter((i) =>
      filter === "installed"
        ? i.id === currentHash
        : filter === "available"
          ? i.available
          : true,
    )
    .sort((a, b) =>
      sort === "name"
        ? a.title.localeCompare(b.title)
        : sort === "season"
          ? (a.season ?? 1000) - (b.season ?? 1000)
          : b.imported_at - a.imported_at,
    );
}
