"""Dequantize the shipped model.gguf back into HF format for adapter training.

    uv run --group train python scripts/secask_dequant.py --out runs/secask-base

Adapters ride on the weights inside model.gguf (the merged lxask SFT model), so a
security LoRA must be trained on exactly those weights, not on the raw instruct
base. transformers' GGUF reader dequantizes into memory but save_pretrained
refuses a GGUF-loaded model, so the tensors are written to safetensors directly
with the model's own config.json. Memory stays near one model: fp16 load, no
second instance.
"""

import argparse
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--model", type=Path, default=Path.home() / ".local/share/lxask/model.gguf")
    parser.add_argument("--out", type=Path, default=Path("runs/secask-base"))
    args = parser.parse_args()

    import torch
    from safetensors.torch import save_file
    from transformers import AutoModelForCausalLM, AutoTokenizer

    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    print(f"dequantizing {args.model} ...")
    source = AutoModelForCausalLM.from_pretrained(
        args.model.parent, gguf_file=args.model.name, dtype=torch.float16
    )
    state, seen = {}, set()
    for k, v in source.state_dict().items():
        v = v.contiguous()
        if v.data_ptr() in seen:
            v = v.clone()
        seen.add(v.data_ptr())
        state[k] = v
    source.config.save_pretrained(out)
    del source
    save_file(state, str(out / "model.safetensors"), metadata={"format": "pt"})
    del state
    try:
        tok = AutoTokenizer.from_pretrained("Qwen/Qwen2.5-Coder-1.5B-Instruct")
    except Exception:
        tok = AutoTokenizer.from_pretrained(args.model.parent, gguf_file=args.model.name)
    tok.save_pretrained(out)
    print(f"HF model -> {out}")


if __name__ == "__main__":
    main()
