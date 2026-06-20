from __future__ import annotations

from pathlib import Path

import yaml

from aggregator.config import NodeConfig, NodesFile, Settings, load_nodes


def test_node_config_name_and_description():
    node = NodeConfig(
        id="gpu-01",
        url="https://node1.example.com",
        name="Lab GPU",
        description="8×A100",
    )
    assert node.display_name == "Lab GPU"
    assert node.description == "8×A100"


def test_node_config_display_name_falls_back_to_id():
    node = NodeConfig(id="gpu-01", url="https://node1.example.com")
    assert node.display_name == "gpu-01"


def test_load_nodes_from_yaml(tmp_path: Path):
    config = tmp_path / "nodes.yaml"
    config.write_text(
        yaml.dump(
            {
                "poll_interval_seconds": 30,
                "nodes": [
                    {
                        "id": "gpu-01",
                        "name": "Lab GPU",
                        "description": "Rack A",
                        "url": "https://node1.example.com",
                    }
                ],
            }
        )
    )
    settings = Settings(nodes_config=config, poll_interval_seconds=60)
    loaded = load_nodes(settings)
    assert loaded.poll_interval_seconds == 60
    assert len(loaded.nodes) == 1
    assert loaded.nodes[0].display_name == "Lab GPU"
