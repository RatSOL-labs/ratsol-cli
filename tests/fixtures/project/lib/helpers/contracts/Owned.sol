// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.20;

abstract contract Owned {
    address public owner = msg.sender;
}
