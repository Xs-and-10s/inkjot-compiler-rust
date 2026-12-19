defmodule Inkjot.EngineTest do
  @moduledoc """
  The engine through the NIF, as the platform will call it: states are
  values, a reading is its log, the same log reads the same way, events
  replay exactly, errors are data, and nothing a story does can take down
  the VM.
  """
  use ExUnit.Case, async: true
  use ExUnitProperties

  alias Inkjot.Engine

  @examples ~w(ex1-the-night-train ex2-the-ninefold-cell ex3-the-fall-of-the-old-regime)

  setup_all do
    inklinks =
      for name <- @examples, into: %{} do
        {:ok, inklink} = Engine.load(File.read!("examples/ir/#{name}.json"))
        {name, inklink}
      end

    %{inklinks: inklinks}
  end

  # Where a random reading may begin, as in the Rust tests.
  @starts [
    {"ex1-the-night-train", %{nib: "cast"}},
    {"ex1-the-night-train", %{nib: "dining@1", pov: "wren"}},
    {"ex1-the-night-train", %{nib: "sleeper@3", pov: "rook"}},
    {"ex2-the-ninefold-cell", %{}},
    {"ex2-the-ninefold-cell", %{nib: "orrery", pov: "eldric"}},
    {"ex2-the-ninefold-cell", %{nib: "ossuary", pov: "roland"}},
    {"ex3-the-fall-of-the-old-regime", %{}}
  ]

  # Something a Linker could do, chosen by `pick`: answer what is asked
  # (always when nothing else is offered), or take a Link.
  defp something(state, pick) do
    view = Engine.view(state)

    case {view.asks, view.links} do
      {[ask | _], links} when links == [] or rem(pick, 3) == 0 ->
        answer(ask, pick) || link(links, pick)

      {_, links} ->
        link(links, pick)
    end
  end

  defp answer(%{kind: "name input"}, _pick), do: {:answer, ["Ash"]}

  defp answer(%{kind: "choose input", options: [_ | _] = options, length: n}, pick) do
    words = for i <- 0..((n || 1) - 1), do: Enum.at(options, rem(pick + i * 7, length(options)))
    {:answer, words}
  end

  defp answer(%{kind: "accuse", voted: false, options: [_ | _] = who, methods: how}, pick) do
    how = if how == [], do: "", else: Enum.at(how, rem(pick, length(how)))
    {:vote, Enum.at(who, rem(pick, length(who))), how, []}
  end

  defp answer(_ask, _pick), do: nil

  defp link([], _pick), do: nil
  defp link(links, pick), do: {:take_link, Enum.at(links, rem(pick, length(links))).id}

  # Play by `picks`, keeping every state. Stops at the end, or at a feature
  # the interpreter does not run yet.
  defp play(inklink, seed, start, picks) do
    {:ok, first} = Engine.start(inklink, seed, start)

    Enum.reduce_while(picks, [first], fn pick, [now | _] = states ->
      case something(now, pick) do
        nil ->
          {:halt, states}

        action ->
          case Engine.act(now, action) do
            {:ok, next} -> {:cont, [next | states]}
            {:error, {:unsupported, _, _}} -> {:halt, states}
          end
      end
    end)
    |> Enum.reverse()
  end

  defp reading do
    gen all(
          start <- StreamData.member_of(@starts),
          seed <- StreamData.integer(1..1000),
          picks <- StreamData.list_of(StreamData.integer(0..19), min_length: 1, max_length: 30)
        ) do
      {start, seed, picks}
    end
  end

  describe "a reading" do
    property "replays to the same views and the same events", %{inklinks: inklinks} do
      check all({{name, start}, seed, picks} <- reading(), max_runs: 40) do
        inklink = inklinks[name]
        live = play(inklink, seed, start, picks)
        log = Engine.actions(List.last(live))
        {:ok, replayed} = Engine.replay_all(inklink, seed, start, log)

        assert length(replayed) == length(live)

        for {a, b} <- Enum.zip(live, replayed) do
          assert Engine.view(a) == Engine.view(b)
          assert Engine.events(a) == Engine.events(b)
        end

        k = rem(seed, length(live))
        {:ok, partway} = Engine.replay(inklink, seed, start, log, k)
        assert Engine.view(partway) == Engine.view(Enum.at(live, k))
      end
    end

    property "never changes a state it acted on", %{inklinks: inklinks} do
      check all({{name, start}, seed, picks} <- reading(), max_runs: 40) do
        states = play(inklinks[name], seed, start, picks)

        for [before, after_] <- Enum.chunk_every(states, 2, 1, :discard) do
          seen = Engine.view(before)
          {:ok, again} = Engine.act(before, List.last(Engine.actions(after_)))
          assert Engine.view(before) == seen
          assert Engine.view(again) == Engine.view(after_)
        end
      end
    end

    property "refuses a Link it does not offer, and changes nothing", %{inklinks: inklinks} do
      check all(
              {{name, start}, seed, picks} <- reading(),
              bogus <- StreamData.string(:alphanumeric, min_length: 1),
              max_runs: 40
            ) do
        state = List.last(play(inklinks[name], seed, start, picks))
        seen = Engine.view(state)

        unless Enum.any?(seen.links, &(&1.id == bogus)) do
          assert {:error, {:not_offered, _, nil}} = Engine.take_link(state, bogus)
        end

        assert Engine.view(state) == seen
      end
    end

    property "reports only events in the catalogue, as the log stores them", %{inklinks: inklinks} do
      check all({{name, start}, seed, picks} <- reading(), max_runs: 40) do
        for state <- play(inklinks[name], seed, start, picks), event <- Engine.events(state) do
          assert %{"type" => type, "type_version" => 1, "origin" => "engine", "data" => data} =
                   event

          assert is_map(data) and Enum.all?(Map.keys(data), &is_binary/1)

          assert type in ~w(nib_shown ending_reached reading_finished checkpoint_reached died
                            rewound echo_ended turn_ended)
        end
      end
    end
  end

  test "meta describes an Inklink before anyone reads it", %{inklinks: inklinks} do
    meta = Engine.meta(inklinks["ex3-the-fall-of-the-old-regime"])
    assert %{title: "The Fall of the Old Regime", kind: "story", mode: "solo", ir: "3"} = meta
    assert meta.povs == ["skittles"]
    assert meta.engine == Engine.engine_version()
  end

  test "a reading of Ex 3 ends at its finale", %{inklinks: inklinks} do
    {:ok, state} = Engine.start(inklinks["ex3-the-fall-of-the-old-regime"], 7)

    last =
      Stream.unfold(state, fn s ->
        case Engine.view(s).links do
          [] -> nil
          links -> {s, elem(Engine.take_link(s, List.last(links).id), 1)}
        end
      end)
      |> Enum.to_list()
      |> List.last()
      |> then(&elem(Engine.take_link(&1, List.last(Engine.view(&1).links).id), 1))

    assert Engine.view(last).over
    assert Engine.ending(last) == "the_list"

    assert Enum.map(Engine.events(last), & &1["type"]) ==
             ~w(nib_shown ending_reached reading_finished)
  end

  test "bad IR is refused, not raised" do
    assert {:error, {:bad_ir, _, nil}} = Engine.load("{")
    assert {:error, {:bad_ir, _, nil}} = Engine.load(<<0xFF, 0xFE>>)

    assert {:error, {:bad_ir, _, nil}} =
             Engine.load(~s({"ir": "2", "config": [], "passages": []}))
  end

  test "a term of the wrong shape raises", %{inklinks: inklinks} do
    {:ok, state} = Engine.start(inklinks["ex3-the-fall-of-the-old-regime"], 1)
    assert_raise ArgumentError, fn -> Engine.act(state, {:jump, "there"}) end

    assert_raise ArgumentError, fn ->
      Engine.start(inklinks["ex3-the-fall-of-the-old-regime"], -1)
    end
  end

  test "build writes the same bytes as the checked-in IR" do
    for name <- @examples do
      {:ok, ir} = Engine.build(File.read!("examples/#{name}.twee"))
      assert ir == File.read!("examples/ir/#{name}.json"), name
    end
  end

  test "a view says who speaks, what is a list's entry, the title, and each option's label",
       %{inklinks: inklinks} do
    {:ok, state} = Engine.start(inklinks["ex3-the-fall-of-the-old-regime"], 1)
    view = Engine.view(state)
    assert Map.has_key?(view, :title)
    assert Enum.all?(view.text, &(Map.has_key?(&1, :speech) and Map.has_key?(&1, :item)))

    speeches =
      for %{speech: %{} = s} = p <- all_text(inklinks["ex3-the-fall-of-the-old-regime"]),
          do: {s, p}

    assert speeches != []

    for {speech, para} <- speeches do
      assert %{who: who, name: name, direction: _} = speech
      assert is_binary(who) and is_binary(name)
      assert String.starts_with?(para.plain, name)
      assert Enum.any?(para.runs, &("cue" in &1.style))
    end

    {:ok, ex2} = Engine.start(inklinks["ex2-the-ninefold-cell"], 1)

    for ask <- Engine.view(ex2).asks do
      assert length(ask.labels) == length(ask.options)
      assert length(ask.method_labels) == length(ask.methods)
      assert Map.has_key?(ask, :max)
    end
  end

  # Every paragraph shown on a few random readings.
  defp all_text(inklink) do
    for seed <- 1..5, reduce: [] do
      acc ->
        {:ok, state} = Engine.start(inklink, seed, %{})
        acc ++ walk(state, seed, 40)
    end
  end

  defp walk(state, _pick, 0), do: Engine.view(state).text

  defp walk(state, pick, n) do
    case something(state, pick) do
      nil ->
        Engine.view(state).text

      action ->
        {:ok, next} = Engine.act(state, action)
        Engine.view(state).text ++ walk(next, pick * 31 + 7, n - 1)
    end
  end

  test "build compiles source, or says what is wrong" do
    assert {:ok, ir} = Engine.build(File.read!("examples/ex3-the-fall-of-the-old-regime.twee"))
    assert {:ok, _} = Engine.load(ir)

    assert {:error, [message | _]} =
             Engine.build(":: StoryTitle\nBroken\n\n:: start\n> [[Go->nowhere]]\n")

    assert message =~ "error"
  end

  @a_bell """
  :: StoryTitle
  A Bell

  :: StoryData
  {"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "hall"}

  :: Inklink [config]
  kind: story
  mode: solo
  pov: ann
  character ann: "Ann" ~ selectable

  :: hall
  The hall.
  > [[Wait->hall]]
  > [[The bell rings->rung]] ~ after 5m

  :: rung
  The bell.
  """

  test "a Link timed in real time is taken when time is said to pass" do
    {:ok, ir} = Engine.build(@a_bell)
    {:ok, inklink} = Engine.load(ir)
    {:ok, state} = Engine.start(inklink, 1, %{})
    links = Engine.view(state).links
    bell = Enum.find(links, &(&1.label == "The bell rings"))
    assert bell.due_in == 300_000
    assert Enum.find(links, &(&1.label == "Wait")).due_in == nil
    assert {:error, {:not_offered, _, _}} = Engine.take_link(state, bell.id)
    {:ok, later} = Engine.act(state, {:wait, 200_000})
    assert Enum.find(Engine.view(later).links, &(&1.id == bell.id)).due_in == 100_000
    {:ok, rung} = Engine.act(later, {:wait, 100_000})
    assert Engine.view(rung).nib == "rung"
    assert Engine.actions(rung) == [{:wait, 200_000}, {:wait, 100_000}]
    {:ok, again} = Engine.replay(inklink, 1, %{}, Engine.actions(rung))
    assert Engine.view(again).nib == "rung"
  end

  @a_cellar """
  :: StoryTitle
  Cellar

  :: StoryData
  {"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "hall"}

  :: Inklink [config]
  kind: story
  mode: solo
  pov: ann
  character ann: "Ann" ~ selectable ~ pronouns she
  place hall: "the hall"
  place cellar: "the cellar"
  way stair: hall - cellar
  checkpoint below ~ on death

  :: hall
  The hall.
  > [[Light a candle->hall:candle]]
  > [[Go down->cellar]]

  :: hall:candle [act]
  retell: "{me} lit a candle in the hall."
  --
  You light it.

  :: cellar
  checkpoint below
  --
  The cellar.
  > [[Touch the wire->cellar:wire]]
  > [[Cut the wire->cellar:cut]]

  :: cellar:wire [act]
  retell: "In the cellar she touched the wire."
  kill me
  --
  It is live.

  :: cellar:cut [act]
  retell: "She cut the wire instead."
  --
  Snip.

  :: retelling [retell]
  retell: by turn
  ~ one chapter per room, on first visit
  ~ fold deaths into "Again, and again."
  --
  {retold}
  """

  test "the retelling, each part with its kind, the same after a replay" do
    {:ok, ir} = Engine.build(@a_cellar)
    {:ok, inklink} = Engine.load(ir)
    {:ok, state} = Engine.start(inklink, 1, %{})
    assert Engine.retelling(state) == []

    take = fn state, label ->
      link = Enum.find(Engine.view(state).links, &(&1.label == label))
      {:ok, next} = Engine.take_link(state, link.id)
      next
    end

    told =
      Enum.reduce(
        ["Light a candle", "Go down", "Touch the wire", "Cut the wire"],
        state,
        &take.(&2, &1)
      )

    assert Engine.retelling(told) == [
             %{kind: "chapter", text: "The hall"},
             %{kind: "paragraph", text: "Ann lit a candle in the hall."},
             %{kind: "chapter", text: "The cellar"},
             %{kind: "folded", text: "Again, and again."},
             %{kind: "paragraph", text: "She cut the wire instead."}
           ]

    {:ok, again} = Engine.replay(inklink, 1, %{}, Engine.actions(told))
    assert Engine.retelling(again) == Engine.retelling(told)
  end

  test "a table: seats, a view each, actions as a seat, and a log that replays" do
    {:ok, ir} = Engine.build(File.read!("examples/drafts/ex7-mafia.twee"))
    {:ok, inklink} = Engine.load(ir)
    assert %{cohort: {5, 12}} = Engine.meta(inklink)
    start = %{seats: List.duplicate("guest", 5)}
    assert {:error, {:story_error, _, _}} = Engine.start(inklink, 1, %{seats: ["guest"]})
    {:ok, state} = Engine.start(inklink, 1, start)
    assert Engine.seats(state) == ~w(guest_1 guest_2 guest_3 guest_4 guest_5)
    {:ok, mine} = Engine.view(state, "guest_2")
    assert mine.pov == "guest_2"
    assert {:error, :no_seat} = Engine.view(state, "guest_9")
    {:ok, named} = Engine.act(state, {:as, "guest_2", {:answer, ["Bea"]}})
    draw = Enum.find(Engine.view(named).links, &(&1.label == "Draw the syndicate"))
    assert {:error, {:not_offered, _, _}} = Engine.act(named, {:take_link, draw.id})
    {:ok, drawn} = Engine.act(named, {:as, "guest_2", {:take_link, draw.id}})

    for seat <- Engine.seats(drawn) do
      assert {:ok, %{nib: "drawn"}} = Engine.view(drawn, seat)
    end

    assert [{:as, "guest_2", {:answer, ["Bea"]}}, {:as, "guest_2", {:take_link, _}}] =
             Engine.actions(drawn)

    {:ok, again} = Engine.replay(inklink, 1, start, Engine.actions(drawn))
    assert Engine.view(again, "guest_4") == Engine.view(drawn, "guest_4")
  end

  test "the lobby: kinds, settings chosen before the start, a vote with no how" do
    {:ok, ir} = Engine.build(File.read!("examples/drafts/ex7-mafia.twee"))
    {:ok, inklink} = Engine.load(ir)

    assert %{selectable: selectable, one_per_linker: ["guest"], settings: [setting]} =
             Engine.meta(inklink)

    assert "guest" in selectable
    refute "guest_1" in selectable

    assert [%{id: "table", label: "the table"} | _] = Engine.meta(inklink).talk

    assert %{
             name: "moderator",
             options: ["engine", "monkeypaw", "storyteller"],
             default: "engine",
             needs_platform: ["monkeypaw"],
             label: "how the game is told",
             opens: [[], [], ["storyteller"]]
           } = setting

    seats = ["storyteller" | List.duplicate("guest", 5)]
    assert {:error, {:story_error, _, _}} = Engine.start(inklink, 1, %{seats: seats})
    start = %{seats: seats, settings: %{moderator: "storyteller"}}
    {:ok, state} = Engine.start(inklink, 1, start)
    {:ok, view} = Engine.view(state, "guest_1")
    assert [%{id: "me.name", answered: false, votes: nil}] = view.asks
    assert [%{id: "table", open: false, speaks: true, as: _}] = view.talk
    {:ok, view} = Engine.view(state, "storyteller")
    assert length(view.talk) == 3

    {:ok, state} = Engine.act(state, {:as, "guest_1", {:answer, "me.name", ["Ann"]}})
    {:ok, view} = Engine.view(state, "guest_1")
    assert [%{answered: true, value: ["Ann"]}] = view.asks
    assert [{:as, "guest_1", {:answer, "me.name", ["Ann"]}}] = Engine.actions(state)
    {:ok, again} = Engine.replay(inklink, 1, start, Engine.actions(state))
    assert Engine.view(again, "guest_1") == Engine.view(state, "guest_1")

    # A jury with no methods takes `nil` for how; with nothing asking, it
    # is refused rather than raised.
    assert {:error, {:not_asking, _, _}} =
             Engine.act(state, {:as, "guest_1", {:vote, "guest_2", nil, []}})
  end

  @round_and_round """
  :: StoryTitle
  Round and Round

  :: StoryData
  {"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "hall"}

  :: Inklink [config]
  kind: story
  mode: solo
  pov: ann
  character ann: "Ann" ~ selectable

  :: hall
  The hall.
  > [[Go round->left]]

  :: left
  next: right
  --
  Left.

  :: right
  next: left
  --
  Right.
  """

  test "a next: loop is refused, and the VM lives" do
    {:ok, ir} = Engine.build(@round_and_round)
    {:ok, inklink} = Engine.load(ir)
    {:ok, hall} = Engine.start(inklink, 1)
    [%{id: id}] = Engine.view(hall).links

    assert {:error, {:step_limit, message, nil}} = Engine.take_link(hall, id)
    assert message =~ "step limit"
    assert Engine.view(hall).nib == "hall"
  end

  test "taking a Link stays under a millisecond, deep into the slowest example",
       %{inklinks: inklinks} do
    inklink = inklinks["ex1-the-night-train"]
    states = play(inklink, 3, %{nib: "dining@1", pov: "wren"}, Enum.to_list(1..40))
    state = List.last(Enum.reject(states, &(Engine.view(&1).links == [])))
    %{links: [%{id: id} | _]} = Engine.view(state)

    times =
      for _ <- 1..200 do
        {micros, {:ok, _}} = :timer.tc(fn -> Engine.take_link(state, id) end)
        micros
      end

    median = Enum.at(Enum.sort(times), 100)
    assert median < 1_000, "take_link took #{median} µs (median of 200)"
  end

  @paced """
  :: StoryTitle
  Paced

  :: StoryData
  {"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "lounge"}

  :: Inklink [config]
  kind: story
  mode: solo
  pov: ann
  character ann: "Ann" ~ selectable

  :: lounge
  He winds it once, twice—

  [after 2s; append]
  The lights die.

  [after 4s]
  When they return, the Professor lies across the table.

  [verse]
  Flame for the fool,
  """

  test "pauses and verse reach the view" do
    {:ok, ir} = Engine.build(@paced)
    {:ok, inklink} = Engine.load(ir)
    {:ok, state} = Engine.start(inklink, 1)

    assert [first, second, verse] = Engine.view(state).text

    assert %{
             pause: nil,
             verse: false,
             runs: [_, %{text: "The lights die.", pause: %{ms: 2000, kind: "after"}}]
           } = first

    assert %{pause: %{ms: 4000, kind: "after"}} = second
    assert %{plain: "Flame for the fool,", verse: true} = verse
  end

  @page """
  :: StoryTitle
  Page

  :: StoryData
  {"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "room"}

  :: Inklink [config]
  kind: story
  mode: solo
  pov: ann
  character ann: "Ann" ~ selectable
  state closed: no

  :: room
  [quote letter ~ by "A. K."]
  Burn this.
  [end]
  Meet me at {redacted "TEN" until closed}.
  """

  test "quotes and redaction reach the view, and the hidden words do not" do
    {:ok, ir} = Engine.build(@page)
    {:ok, inklink} = Engine.load(ir)
    {:ok, state} = Engine.start(inklink, 1)

    assert [letter, meet] = Engine.view(state).text
    assert %{plain: "Burn this.", quote: %{kind: "letter", by: "A. K.", first: true}} = letter
    assert %{plain: "Meet me at ███.", quote: nil} = meet
    assert %{text: "███", style: ["redacted"], pause: nil} in meet.runs
    refute meet.plain =~ "TEN"
  end

  @ford """
  :: StoryTitle
  The Ford

  :: StoryData
  {"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "ford"}

  :: Inklink [config]
  kind: story
  mode: solo
  pov: nell
  character nell: "Nell" ~ selectable
  resource inquests: 3
  state trust: 0 ~ track

  :: ford
  title: "The Ford"
  --
  The ferryman holds out his *hand*.
  > [[Pay the ferryman->bank]] ~ id pay ~ then raise trust 1
  > [[Swim across in the dark->bank]] ~ inquest ~ id swim
  > [[Steal the boat->bank]] ~ inquest ~ id steal ~ inquest from bank

  :: bank [finale]
  The far bank.
  """

  test "forks cross only when asked, and a taken fork replays" do
    {:ok, ir} = Engine.build(@ford)
    {:ok, inklink} = Engine.load(ir)
    assert %{inquests: 3} = Engine.meta(inklink)
    {:ok, ford} = Engine.start(inklink, 1)

    view = Engine.view(ford)
    assert Enum.map(view.links, & &1.id) == ["pay"]
    assert [%{plain: "The ferryman holds out his hand.", runs: runs}] = view.text
    assert %{text: "hand", style: ["italic"], pause: nil} in runs

    assert {:ok, [%{id: "swim"}, %{id: "steal"}]} = Engine.forks(ford, "pay")
    assert {:ok, [%{id: "steal"}]} = Engine.forks(ford, "pay", "bank")
    assert {:ok, true} = Engine.any_forks(ford)
    assert Engine.asked_from(inklink, "bank") == ["ford"]
    assert {:error, {:not_offered, _, nil}} = Engine.take_link(ford, "swim")

    {:ok, swum} = Engine.take_fork(ford, "swim")
    assert Engine.view(swum).nib == "bank"
    assert Engine.actions(swum) == [{:take_fork, "swim", nil}]
    {:ok, again} = Engine.replay(inklink, 1, %{}, Engine.actions(swum))
    assert Engine.view(again) == Engine.view(swum)

    {:ok, paid} = Engine.take_link(ford, "pay")
    assert [%{"data" => %{"changes" => %{"trust" => [0, 1]}}} | _] = Engine.events(paid)
  end

  test "the story map" do
    {:ok, ir} = Engine.build(@ford)
    {:ok, inklink} = Engine.load(ir)
    %{nodes: nodes, edges: edges} = Engine.map(inklink)
    assert Enum.map(nodes, &{&1.id, &1.title}) == [{"ford", "The Ford"}, {"bank", nil}]

    assert Enum.map(edges, &{&1.kind, &1.id, &1.stands_in_for}) ==
             [{:link, "pay", nil}, {:fork, "swim", "pay"}, {:fork, "steal", "pay"}]
  end
end
