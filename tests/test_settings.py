import pytest

from genie.config.settings import load_settings


def test_load_settings_reads_env(monkeypatch, tmp_path):
    monkeypatch.setenv("MINIMAX_API_KEY", "k")
    monkeypatch.setenv("MINIMAX_BASE_URL", "https://example.test/v1")
    monkeypatch.setenv("GENIE_MODEL", "some-model")
    s = load_settings(root=tmp_path)
    assert s.minimax_api_key == "k"
    assert s.minimax_base_url == "https://example.test/v1"
    assert s.model == "some-model"
    assert s.db_path == tmp_path / "data" / "demo.duckdb"
    assert s.agents_dir == tmp_path / "agents"
    assert s.users_file == tmp_path / "config" / "users.yaml"


def test_load_settings_reads_dotenv_file(tmp_path):
    (tmp_path / ".env").write_text(
        "MINIMAX_API_KEY=from-file\nMINIMAX_BASE_URL=https://file.test/v1\n", encoding="utf-8"
    )
    s = load_settings(root=tmp_path)
    assert s.minimax_api_key == "from-file"
    assert s.minimax_base_url == "https://file.test/v1"
    assert s.model == "MiniMax-M4"


def test_environment_wins_over_dotenv(monkeypatch, tmp_path):
    (tmp_path / ".env").write_text("MINIMAX_API_KEY=from-file\n", encoding="utf-8")
    monkeypatch.setenv("MINIMAX_API_KEY", "from-env")
    assert load_settings(root=tmp_path).minimax_api_key == "from-env"


def test_load_settings_requires_key(monkeypatch, tmp_path):
    monkeypatch.delenv("MINIMAX_API_KEY", raising=False)
    with pytest.raises(RuntimeError, match="MINIMAX_API_KEY"):
        load_settings(root=tmp_path)


def test_build_model_points_at_minimax(monkeypatch, tmp_path):
    from genie.config.models import build_model

    monkeypatch.setenv("MINIMAX_API_KEY", "k")
    model = build_model(load_settings(root=tmp_path))
    assert model.model_name == "MiniMax-M4"
    assert str(model.openai_api_base) == "https://api.minimax.cn/v1"
