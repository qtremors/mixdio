/* SPDX-License-Identifier: GPL-3.0-only */
(() => {
  "use strict";
  // Everything on the page can be read and downloaded without this file.
  const find = (id) => document.getElementById(id);
  const still = matchMedia("(prefers-reduced-motion: reduce)");

  // Parts of the page rise into place the first time they are scrolled to.
  const sight = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        entry.target.classList.add("seen");
        sight.unobserve(entry.target);
      }
    },
    { rootMargin: "0px 0px -12% 0px" },
  );
  document.querySelectorAll(".reveal").forEach((part) => sight.observe(part));

  // Calls back with whether a part is in view.
  const watch = (part, threshold, seen) =>
    new IntersectionObserver(([entry]) => seen(entry.isIntersecting), { threshold }).observe(part);

  // The tour goes from page to page until someone picks one.
  const tour = find("tour");
  const hero = tour.closest(".hero");
  const tabs = [...tour.querySelectorAll(".tab")];
  const views = [...tour.querySelectorAll(".view")];
  const glows = [
    ["#b0246a", "#4a2fc0"],
    ["#c2542c", "#7a2f9c"],
    ["#c04a86", "#4636b4"],
    ["#a52a8c", "#1f6fc0"],
    ["#b0246a", "#2f4fc0"],
    ["#c07a24", "#8a2f5c"],
    ["#5a35c8", "#1478b8"],
    ["#d0577c", "#3a2a9a"],
  ];
  let at = 0;
  const show = (index) => {
    if (index === at) return;
    tour.style.setProperty("--way", index > at ? 1 : -1);
    views.forEach((view, other) => {
      view.classList.toggle("left", other === at);
      view.classList.toggle("shown", other === index);
    });
    at = index;
    mark();
    // The picture after this one is ready before it is needed.
    views[(at + 1) % views.length].querySelector("img").loading = "eager";
    hero.style.setProperty("--one", glows[at][0]);
    hero.style.setProperty("--two", glows[at][1]);
  };
  const mark = () => {
    tabs.forEach((tab, index) => {
      tab.setAttribute("aria-selected", index === at);
      tab.tabIndex = index === at ? 0 : -1;
    });
    // Brings the tab into view sideways without moving the page.
    const { offsetLeft, offsetWidth, parentElement: strip } = tabs[at];
    strip.scrollTo({ left: offsetLeft - strip.offsetLeft - (strip.clientWidth - offsetWidth) / 2, behavior: still.matches ? "auto" : "smooth" });
  };
  const pause = find("tour-pause");
  const run = (wanted) => {
    tour.classList.toggle("running", wanted);
    pause.classList.toggle("playing", wanted);
    pause.setAttribute("aria-label", wanted ? "Pause the tour" : "Play the tour");
  };
  views.forEach((view, index) => {
    view.setAttribute("role", "tabpanel");
    view.setAttribute("aria-labelledby", tabs[index].id);
  });
  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => {
      run(false);
      show(index);
    });
    // The bar in the tab is also the clock: when it is full, the next page comes.
    tab.addEventListener("animationend", () => {
      if (tour.classList.contains("running")) show((index + 1) % tabs.length);
    });
  });
  tour.querySelector(".tabs").addEventListener("keydown", (event) => {
    const to = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: tabs.length - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    run(false);
    show((to + tabs.length) % tabs.length);
    tabs[at].focus({ preventScroll: true });
  });
  pause.addEventListener("click", () => run(!tour.classList.contains("running")));
  pause.hidden = still.matches;
  tour.classList.add("live");
  mark();
  run(!still.matches);
  const rest = () => tour.classList.toggle("resting", away || tour.querySelector(".tour-tilt").matches(":hover"));
  let away = false;
  watch(tour, 0.3, (seen) => {
    away = !seen;
    rest();
  });
  tour.addEventListener("pointerover", rest);
  tour.addEventListener("pointerleave", rest);

  // The lyrics view: when each word starts, in seconds.
  const song = [
    [0.4, "The harbor hums a quarter tone too low", 4.2],
    [5.2, "I count the boats and let the evening go", 4.4],
    [10.4, "You left a light on somewhere past the pier", 4.6],
    [15.8, "And every wave keeps saying you were here", 4.4],
    [22, "Slow tide, carry me over", 3.4],
    [26.4, "Slow tide, bring me in closer", 3.6],
    [31, "All of the night in the palm of your hand", 4.4],
    [36.2, "Turning to silver and turning to sand", 4.2],
  ];
  const length = 43;
  const player = find("player");
  const toggle = find("player-toggle");
  const holder = find("lyrics-lines");
  const progress = find("player-progress");
  let position = 0;
  let playing = false;
  let chosen = false; // Whether someone pressed the button, which counts more than scrolling.
  let last = 0;

  const lines = song.map(([start, text, lasts]) => {
    const line = document.createElement("button");
    line.type = "button";
    line.className = "line";
    const letters = text.length;
    let sung = 0;
    const words = text.split(" ").map((word, index) => {
      const part = document.createElement("span");
      part.textContent = word;
      if (index) line.append(" ");
      line.append(part);
      const at = start + (sung / letters) * lasts;
      sung += word.length + 1;
      return { part, at };
    });
    line.addEventListener("click", () => {
      position = start;
      chosen = true;
      play(true);
      draw();
    });
    return { line, start, words };
  });

  const draw = () => {
    const now = lines.findLastIndex(({ start }) => start <= position);
    lines.forEach(({ line, words }, index) => {
      line.classList.toggle("now", index === now);
      if (index !== now) return;
      for (const { part, at } of words) part.classList.toggle("sung", at <= position);
    });
    const line = lines[Math.max(now, 0)].line;
    const middle = holder.parentElement.clientHeight * 0.42;
    holder.style.transform = `translateY(${middle - line.offsetTop - line.offsetHeight / 2}px)`;
    progress.style.transform = `scaleX(${position / length})`;
  };
  const step = (time) => {
    if (!playing) return;
    position += Math.min((time - last) / 1000, 0.25);
    last = time;
    if (position >= length) position = 0;
    draw();
    requestAnimationFrame(step);
  };
  const play = (wanted) => {
    if (playing === wanted) return;
    playing = wanted;
    player.classList.toggle("playing", playing);
    toggle.setAttribute("aria-label", playing ? "Pause the lyrics" : "Play the lyrics");
    if (playing) {
      last = performance.now();
      requestAnimationFrame(step);
    }
  };
  holder.replaceChildren(...lines.map(({ line }) => line));
  player.classList.add("live");
  toggle.hidden = false;
  toggle.addEventListener("click", () => {
    chosen = true;
    play(!playing);
  });
  draw();
  document.fonts?.ready.then(draw);
  addEventListener("resize", draw);
  // It plays while it is in view, unless movement is unwelcome or someone paused it.
  let wasPlaying = false;
  new IntersectionObserver(
    ([entry]) => {
      if (!entry.isIntersecting) {
        wasPlaying = playing;
        play(false);
      } else if (chosen ? wasPlaying : !still.matches) {
        play(true);
      }
    },
    { threshold: 0.35 },
  ).observe(player);

  // A search to try, over the music in the pictures.
  const library = [
    "Isla Moreau|Slow Tide|2025|Dream Pop|Low Water|Slow Tide|Salt on the Glass|Every Harbor Light|Undertow|A Room Facing West|Driftwood|Home by Morning",
    "Kuroi Sound|Velvet Telemetry|2024|Electronic|Handshake|Velvet Telemetry|Carrier Wave|Night Shift Protocol|Phase Lock|Soft Reset|Last Known Signal",
    "Nora Vance|Cedar & Strings|2023|Folk|Porch Light|Cedar & Strings|Letters from August|The Long Way Down|Kindling|Wren|Fence Line|Quiet Company",
    "Aether & Pulse|Midnight Frequencies|2024|Synthwave|Exit 9|Midnight Frequencies|Glass Avenue|Chrome Heart|Overpass|Neon Weather|Afterimage",
    "Tomás Arriaga|Patio de Luz|2022|Latin Jazz|Mediodía|Patio de Luz|La Escalera|Azulejo|Café Frío|Tarde Lenta|Farol",
    "The Paper Lanterns|Small Hours|2021|Indie Rock|Streetlight Season|Small Hours|Borrowed Coat|Telephone Wire|Half the City|Matchbook|Stay Till It Rains|Curtains",
    "Saoirse Lind|Northern Room|2025|Ambient|First Snow|Northern Room|Birch|Breath|Window Frost|Thaw",
    "Okonkwo Quartet|Blue Ledger|2019|Jazz|Opening Balance|Blue Ledger|Carry the One|Interest|Margin Notes|Closing Time",
    "Mira Solano|Paloma|2024|R&B|Paloma|Honey Hour|Say It Slower|Silk|Two Glasses|Undone|Sunday Skin",
    "Aether & Pulse|Prism Weather|2023|Synthwave|Condensation|Prism Weather|Greenhouse|Refraction Study|Clear Skies|Pollen|Dew Point",
    "Halden|Field Notes|2020|Post-Rock|Survey|Field Notes|Marker 12|Tall Grass|Magnetic North|The Return",
    "June Avery|Peach Season|2025|Pop|Peach Season|Call Me Later|Lemonade Teeth|Parking Lot|Good at This|Confetti|Bad Timing",
    "Sable Wren|Ash & Honey|2022|Soul|Ash & Honey|Slow Burn|Mama's Radio|Copper Moon|Tenderly|Hold the Door",
    "Ferro|Concrete Garden|2024|Techno|Rebar|Concrete Garden|Pressure|Loading Dock|Steel Bloom|04:44",
    "Yuki Amano|Paper Cranes|2021|Classical|Prelude: A Single Sheet|Paper Cranes|Valley Fold|Mountain Fold|A Thousand|Postlude",
    "Isla Moreau|Lanterns|2022|Dream Pop|Lanterns|Paper Boats|Dusk Parade|Slow Dance|Fireflies|The Last Ferry",
    "Northbound Local|Timetables|2018|Indie Rock|Platform 2|Timetables|Window Seat|Delay|Suburbs|Terminus",
    "Aether & Pulse|Neon Shrine|2022|Synthwave|Torii|Neon Shrine|Vending Machine Glow|Rain on Asphalt|Lucky Cat|Fade Lines",
    "Celeste Oduya|Gold Standard|2023|Soul|Gold Standard|Church Shoes|Everything She Said|Slow Applause|Velvet Rope|Encore",
    "Royal Ensemble|Live at Symphony Hall|2017|Classical|Overture|Adagio|Scherzo|Intermezzo|Finale",
    "Aether & Pulse|Analog Dawn|2021|Synthwave|Warm Up|Analog Dawn|Patch Cables|Sunrise Drive|Tape Hiss|Slow Fade",
    "Low Meadow|Rain Kit|2024|Lo-Fi|Drizzle|Rain Kit|Tea First|Page 40|Window Drum|Umbrella|Puddles",
    "Vera Koslov|Nocturnes for No One|2020|Classical|Nocturne I|Nocturne II|Nocturne III|Nocturne IV|Nocturne V",
    "The Paper Lanterns|Postcards|2024|Indie Rock|Greetings From|Postcards|Motel Pool|Wish You Were|Sunburn|Return to Sender",
  ].flatMap((entry, index) => {
    const [artist, album, year, genre, ...titles] = entry.split("|");
    return titles.map((title, track) => ({ artist, album, year: +year, genre, title, track, index }));
  });
  const plain = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  for (const song of library) song.text = plain(`${song.title} ${song.artist} ${song.album}`);
  const compare = { ">=": (a, b) => a >= b, "<=": (a, b) => a <= b, ">": (a, b) => a > b, "<": (a, b) => a < b, ":": (a, b) => a === b, "=": (a, b) => a === b };
  const search = (query) => {
    const words = [];
    const tests = plain(query).split(/\s+/).filter(Boolean).map((part) => {
      const [, field, sign, value] = part.match(/^(genre|artist|album|title|year)(>=|<=|[:=<>])(.*)$/) ?? [];
      if (field === "year") return (song) => !value || compare[sign](song.year, +value);
      if (field) return (song) => plain(song[field]).includes(value);
      words.push(part);
      return (song) => song.text.includes(part);
    });
    const first = words.join(" ");
    const rank = (song) => (first && plain(song.title).startsWith(first) ? 0 : first && plain(song.title).includes(first) ? 1 : 2);
    const hits = tests.length ? library.filter((song) => tests.every((test) => test(song))) : [];
    return { words, hits: hits.sort((a, b) => rank(a) - rank(b) || a.title.localeCompare(b.title)) };
  };
  // Marks what was typed, accents or not.
  const marked = (text, words) => {
    const folded = [...text].map((letter) => plain(letter) || " ").join("");
    const word = words.find((word) => folded.includes(word));
    if (!word || folded.length !== text.length) return [text];
    const start = folded.indexOf(word);
    const mark = document.createElement("mark");
    mark.textContent = text.slice(start, start + word.length);
    return [text.slice(0, start), mark, text.slice(start + word.length)];
  };
  const make = (kind, ...inside) => {
    const element = document.createElement(kind);
    element.append(...inside);
    return element;
  };
  const finder = find("finder");
  const field = Object.assign(document.createElement("input"), { type: "search", placeholder: "Search this library", spellcheck: false, autocomplete: "off" });
  field.setAttribute("aria-label", "Search a small example library");
  const count = document.createElement("output");
  const list = document.createElement("ol");
  const look = () => {
    const { words, hits } = search(field.value);
    const shown = field.value.trim() ? hits : library.filter(({ track }) => track === 1);
    count.textContent = shown.length ? `${field.value.trim() ? hits.length : library.length} ${hits.length === 1 ? "song" : "songs"}` : "Nothing here has that name.";
    list.replaceChildren(
      ...shown.slice(0, 5).map((song, n) => {
        const cover = document.createElement("i");
        cover.style.setProperty("--at", `${(song.index % 6) * 20}% ${Math.floor(song.index / 6) * 33.333}%`);
        const about = make("div", make("b", ...marked(song.title, words)), make("span", ...marked(`${song.artist} · ${song.album}`, words)));
        const row = make("li", cover, about, make("small", `${song.genre}, ${song.year}`));
        row.className = "hit";
        row.style.setProperty("--n", n);
        return row;
      }),
    );
  };
  // Types an example by itself, until someone else does.
  const tries = [...find("tries").children];
  let typing = 0;
  const stop = () => {
    clearTimeout(typing);
    typing = -1;
    finder.classList.remove("typing");
  };
  const type = (text, length = 1) => {
    finder.classList.add("typing");
    field.value = text.slice(0, length);
    look();
    if (length < text.length) typing = setTimeout(type, 75, text, length + 1);
    else finder.classList.remove("typing");
  };
  finder.replaceChildren(field, count, list);
  finder.classList.add("live");
  find("tries").hidden = false;
  look();
  field.addEventListener("pointerdown", stop);
  field.addEventListener("focus", stop);
  field.addEventListener("input", look);
  for (const button of tries) {
    button.addEventListener("click", () => {
      stop();
      if (still.matches) {
        field.value = button.textContent;
        look();
      } else type(button.textContent);
    });
  }
  watch(finder, 0.6, (seen) => {
    if (seen && typing === 0 && !still.matches) typing = setTimeout(type, 600, tries[0].textContent);
  });

  // The cover of a playlist: the place of each album, as left, top, width, and height in sixths.
  const places = {
    1: [[0, 0, 6, 6]],
    2: [[0, 0, 3, 6], [3, 0, 3, 6]],
    3: [[0, 0, 2, 6], [2, 0, 2, 6], [4, 0, 2, 6]],
    4: [[0, 0, 3, 3], [3, 0, 3, 3], [0, 3, 3, 3], [3, 3, 3, 3]],
    6: [[0, 0, 4, 4], [4, 0, 2, 2], [4, 2, 2, 2], [0, 4, 2, 2], [2, 4, 2, 2], [4, 4, 2, 2]],
    9: [0, 1, 2, 3, 4, 5, 6, 7, 8].map((n) => [(n % 3) * 2, Math.floor(n / 3) * 2, 2, 2]),
  };
  const mosaic = find("mosaic");
  const drawn = mosaic.querySelector(".drawn");
  const pieces = [...mosaic.querySelectorAll("img:not(.drawn)")];
  const counts = [...find("covers-choice").children];
  const draws = find("covers-draw");
  let drawing = 0;
  let coverRequest = 0;
  const arrange = (wanted) => {
    coverRequest += 1;
    drawn.classList.remove("shown");
    mosaic.setAttribute(
      "aria-label",
      wanted === 1
        ? "The cover of a playlist, showing 1 of its albums"
        : `The cover of a playlist, made of ${wanted} of its albums`,
    );
    for (const button of counts) button.setAttribute("aria-pressed", +button.dataset.count === wanted);
    pieces.forEach((piece, index) => {
      // Albums that have no place wait beyond the lower right corner.
      const [x, y, w, h] = places[wanted][index] ?? [6, 6, 2, 2];
      for (const [name, value] of Object.entries({ x, y, w, h })) {
        // A hair wider than its place, so that no line shows between two albums.
        const more = (name === "w" || name === "h") && value < 6 ? 0.1 : 0;
        piece.style.setProperty(`--${name}`, `${(value / 6) * 100 + more}%`);
      }
    });
  };
  let touched = false;
  for (const button of counts) {
    button.addEventListener("click", () => {
      touched = true;
      arrange(+button.dataset.count);
    });
  }
  draws.addEventListener("click", async () => {
    touched = true;
    const request = ++coverRequest;
    const picture = new Image();
    drawing = (drawing % 6) + 1;
    const shownDrawing = drawing;
    picture.src = `assets/drawn/${shownDrawing}.webp`;
    await picture.decode().catch(() => {});
    if (request !== coverRequest) return;
    drawn.classList.remove("shown");
    void drawn.offsetWidth; // Lets the movement start again.
    drawn.src = picture.src;
    drawn.classList.add("shown");
    mosaic.setAttribute("aria-label", `A generated playlist cover, variation ${shownDrawing} of 6`);
    draws.textContent = "Generate another";
    for (const button of counts) button.setAttribute("aria-pressed", false);
  });
  find("covers-choice").hidden = false;
  draws.hidden = false;
  arrange(9);
  // Shows once by itself that the cover can change.
  let shownOnce = false;
  watch(mosaic, 0.7, (seen) => {
    if (!seen || shownOnce || touched || still.matches) return;
    shownOnce = true;
    [4, 3, 6, 9].forEach((wanted, step) => setTimeout(() => touched || arrange(wanted), 900 + step * 1500));
  });

  // Direct downloads and public numbers from GitHub. Without them, links lead to the release page.
  const api = "https://api.github.com/repos/qtremors/mixdio";
  const number = new Intl.NumberFormat("en");
  const ask = async (path) => {
    const response = await fetch(api + path, {
      headers: { Accept: "application/vnd.github+json" },
      signal: AbortSignal.timeout(10000),
    });
    if (!response.ok) throw new Error(`GitHub ${response.status}`);
    return response.json();
  };
  const ours = (link) =>
    typeof link === "string" && link.startsWith("https://github.com/qtremors/mixdio/releases/");

  ask("/releases/latest")
    .then(({ tag_name: tag, html_url: page, assets = [], published_at: date }) => {
      if (!ours(page)) return;
      for (const button of document.querySelectorAll("[data-asset]")) {
        const file = assets.find(({ name }) => name.endsWith(button.dataset.asset));
        if (!file || !ours(file.browser_download_url)) continue;
        button.href = file.browser_download_url;
        const size = document.createElement("small");
        size.textContent = `${(file.size / 1e6).toFixed(file.size < 2e7 ? 1 : 0)} MB`;
        button.append(size);
      }
      const link = document.createElement("a");
      link.href = page;
      link.textContent = `Version ${tag.replace(/^v/, "")}`;
      const day = new Date(date).toLocaleDateString("en", { dateStyle: "long" });
      find("release-meta").replaceChildren(link, `, released on ${day}.`);
    })
    .catch(() => {});
  Promise.all([ask(""), ask("/releases?per_page=100")])
    .then(([repository, releases]) => {
      const downloads = releases
        .flatMap(({ assets = [] }) => assets)
        .reduce((total, { download_count: count = 0 }) => total + count, 0);
      find("gh-stars").textContent = number.format(repository.stargazers_count);
      find("gh-forks").textContent = number.format(repository.forks_count);
      find("gh-downloads").textContent = number.format(downloads);
      find("stats").hidden = false;
    })
    .catch(() => {});
})();
