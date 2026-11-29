defmodule Inkjot.Native do
  @moduledoc false
  # The NIF itself (`native/inkjot_nif`). Call `Inkjot.Engine` instead.
  #
  # Always built in release mode: the engine's step limit keeps its stack
  # small in release, and a debug build needs several times more, which a
  # scheduler thread may not have.

  use Rustler,
    otp_app: :inkjot,
    crate: "inkjot_nif",
    path: "native/inkjot_nif",
    mode: :release

  def engine_version, do: err()
  def build(_source), do: err()
  def load(_ir), do: err()
  def meta(_inklink), do: err()
  def start(_inklink, _seed, _start), do: err()
  def view(_state), do: err()
  def view_of(_state, _seat), do: err()
  def seats(_state), do: err()
  def events(_state), do: err()
  def actions(_state), do: err()
  def seed(_state), do: err()
  def ending(_state), do: err()
  def retelling(_state), do: err()
  def act(_state, _action), do: err()
  def take_link(_state, _id), do: err()
  def forks(_state, _link, _from), do: err()
  def any_forks(_state, _from), do: err()
  def take_fork(_state, _fork, _from), do: err()
  def asked_from(_inklink, _nib), do: err()
  def map(_inklink), do: err()
  def replay(_inklink, _seed, _start, _actions, _upto), do: err()
  def replay_all(_inklink, _seed, _start, _actions), do: err()

  defp err, do: :erlang.nif_error(:nif_not_loaded)
end
