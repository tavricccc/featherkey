//! Repairing keys whose restored security stopped inheriting from their parent.
use super::*;

pub fn inheritance_plan(current: &Saved, original: &Saved) -> (Saved, usize) {
    fn visit(current: &mut Tree, old: &Tree) -> usize {
        let mut count = 0;
        if current.security.len() >= 4 && old.security.len() >= 4 {
            let old_control = u16::from_le_bytes([old.security[2], old.security[3]]);
            let mut legacy = old.security.clone();
            legacy[3] &= !4;
            if old_control & 0x400 != 0
                && legacy == current.security
                && old.security != current.security
            {
                current.security = old.security.clone();
                count += 1;
            }
        }
        for (name, child) in &mut current.children {
            if let Some(old) = old.children.get(name) {
                count += visit(child, old);
            }
        }
        count
    }
    let mut proposed = current.clone();
    let count = if current.location == original.location {
        match (&mut proposed.tree, &original.tree) {
            (Some(current), Some(old)) => visit(current, old),
            _ => 0,
        }
    } else {
        0
    };
    (proposed, count)
}
pub fn repair_inheritance(plan: &Saved) -> Result<()> {
    unsafe fn visit(handle: HKEY, tree: &Tree) -> Result<()> {
        let actual = read_tree(handle)?;
        if actual.security != tree.security {
            let mut legacy = tree.security.clone();
            if legacy.len() < 4 {
                return Err("權限繼承紀錄有誤。".into());
            }
            legacy[3] &= !4;
            if legacy != actual.security {
                return Err("權限已被其他操作修改，未覆寫現有存取規則。".into());
            }
            restore_security(handle, &tree.security)?;
        }
        for (name, child) in &tree.children {
            let key = open(handle, name, KEY_ALL_ACCESS)?.ok_or("權限修復期間登錄項目已變更。")?;
            visit(key.0, child)?;
        }
        Ok(())
    }
    if let Some(tree) = &plan.tree {
        // SAFETY: the key stays open while `visit` uses its handle.
        unsafe {
            let key = open(
                plan.location.root(),
                &plan.location.path,
                KEY_ALL_ACCESS | plan.location.view(),
            )?
            .ok_or("原安裝登錄項目已不存在。")?;
            visit(key.0, tree)?;
        }
    }
    let observed = capture(plan.location.clone())?;
    // Repair never writes registry data, and only the planned metadata may differ.
    if observed != *plan {
        return Err("舊版權限繼承修復校驗失敗。".into());
    }
    Ok(())
}
