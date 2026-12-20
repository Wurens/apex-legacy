import { useState } from "react";
import covers from "virtual:season-covers";
import collectionArt from "../site/assets/seasons.webp";

export function Poster({ id, season }: { id?: string; season: number }) {
  const [failed, setFailed] = useState<string>();
  const image = id && covers[id];
  if (image && image !== failed) {
    return (
      <img
        src={image}
        alt=""
        draggable={false}
        onError={() => setFailed(image)}
      />
    );
  }
  // Seasons without a dedicated video share the illustrated collection artwork.
  return (
    <img
      className="collection-art"
      src={collectionArt}
      alt=""
      draggable={false}
      style={{
        transform:
          "translate(" +
          (season % 2 ? "-50%" : "0") +
          ", " +
          (season % 4 >= 2 ? "-50%" : "0") +
          ")",
      }}
    />
  );
}
