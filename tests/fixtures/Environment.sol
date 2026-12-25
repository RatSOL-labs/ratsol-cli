// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// Contracts that depend on what the model of `ratsol verify` leaves out: the block, the transaction,
// other accounts and the contract's own address. Each is UNSUPPORTED.

// Correct on every chain, but not at the timestamp 0 a replay would run at.
contract Deadline {
    uint256 public x;

    function set(uint256 v) external {
        require(block.timestamp >= 1);
        x = v;
    }
}

// Only the constructor reads the block.
contract CreatedAt {
    uint256 public x;

    constructor() {
        x = block.number;
    }
}

// Only the constructor creates a contract.
contract Creates {
    uint256 public x;

    constructor() {
        assembly {
            sstore(0, create(0, 0, 0))
        }
    }
}

// Only the constructor reads another account's code.
contract CodeHash {
    bool public x;

    constructor() {
        x = msg.sender.codehash == 0;
    }
}

contract Origin {
    address public x;

    function set() external {
        x = tx.origin;
    }
}

contract Balance {
    uint256 public x;

    function set() external {
        x = address(this).balance;
    }
}

contract Self {
    address public x;

    function set() external {
        x = address(this);
    }
}

contract Sends {
    uint256 public x;

    function send(address to) external {
        x = 1;
        (bool ok,) = to.call("");
        require(ok);
    }
}

contract Destroys {
    uint256 public x;

    function destroy(address to) external {
        x = 1;
        assembly {
            selfdestruct(to)
        }
    }
}
